use serde_json::Value;
use std::collections::{HashMap, HashSet};
use crate::engine::format::parse_json_or_yaml;
use crate::engine::models::{CollectionItem, RequestState, HttpMethod, BodyType, MultipartField, RequestBody};

/// Insomnia v5 (`collection.insomnia.rest/5.0`) is the format used by newer
/// versions of the app, exported as YAML by default. `spec.insomnia.rest/5.0`
/// is the "design document" variant — an OpenAPI spec paired with a
/// collection — and carries the same `collection` tree.
fn is_insomnia_v5(v: &Value) -> bool {
    matches!(v["type"].as_str(), Some(t) if t.starts_with("collection.insomnia.rest/") || t.starts_with("spec.insomnia.rest/"))
}

pub fn is_insomnia_collection(v: &Value) -> bool {
    (v["_type"].as_str() == Some("export") && v["resources"].is_array()) || is_insomnia_v5(v)
}

pub fn parse_insomnia(content: &str) -> Result<CollectionItem, String> {
    let v: Value = parse_json_or_yaml(content)?;

    if is_insomnia_v5(&v) {
        return parse_insomnia_v5(&v);
    }

    let resources = v["resources"].as_array()
        .ok_or_else(|| "No 'resources' array found in Insomnia export".to_string())?;

    let workspace = resources.iter().find(|r| r["_type"].as_str() == Some("workspace"));
    let title = workspace.and_then(|w| w["name"].as_str()).unwrap_or("Imported Collection").to_string();

    let ids: HashSet<&str> = resources.iter().filter_map(|r| r["_id"].as_str()).collect();
    let root_id = workspace
        .and_then(|w| w["_id"].as_str())
        .or_else(|| {
            resources.iter()
                .find(|r| matches!(r["_type"].as_str(), Some("request") | Some("request_group")))
                .and_then(|r| r["parentId"].as_str())
                .filter(|p| !ids.contains(p))
        })
        .unwrap_or("");

    let mut children: HashMap<&str, Vec<&Value>> = HashMap::new();
    for r in resources {
        if let Some(parent_id) = r["parentId"].as_str() {
            children.entry(parent_id).or_default().push(r);
        }
    }
    for list in children.values_mut() {
        list.sort_by(|a, b| {
            let ka = a["metaSortKey"].as_f64().unwrap_or(0.0);
            let kb = b["metaSortKey"].as_f64().unwrap_or(0.0);
            ka.partial_cmp(&kb).unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    let items = build_items(root_id, &children);

    Ok(CollectionItem::Folder {
        name: title,
        items,
        source_url: None,
    })
}

fn build_items(parent_id: &str, children: &HashMap<&str, Vec<&Value>>) -> Vec<CollectionItem> {
    let mut result = Vec::new();
    if let Some(list) = children.get(parent_id) {
        for item in list {
            match item["_type"].as_str() {
                Some("request_group") => {
                    let name = item["name"].as_str().unwrap_or("Folder").to_string();
                    let id = item["_id"].as_str().unwrap_or("");
                    result.push(CollectionItem::Folder {
                        name,
                        items: build_items(id, children),
                        source_url: None,
                    });
                }
                Some("request") => {
                    let name = item["name"].as_str().unwrap_or("Request").to_string();
                    if let Some(req) = parse_request(item, &name) {
                        result.push(CollectionItem::Request(name, req));
                    }
                }
                _ => {}
            }
        }
    }
    result
}

/// Insomnia v5 collections are already a nested tree (a `collection` array of
/// items, folders carrying a `children` array), unlike v4's flat
/// `resources` list keyed by `parentId`/`metaSortKey` — so no reconstruction
/// is needed, just a walk in array order.
fn parse_insomnia_v5(v: &Value) -> Result<CollectionItem, String> {
    let title = v["name"].as_str().unwrap_or("Imported Collection").to_string();
    let items = v["collection"].as_array()
        .map(|arr| build_items_v5(arr))
        .unwrap_or_default();

    Ok(CollectionItem::Folder {
        name: title,
        items,
        source_url: None,
    })
}

fn build_items_v5(list: &[Value]) -> Vec<CollectionItem> {
    let mut result = Vec::new();
    for item in list {
        if let Some(children) = item["children"].as_array() {
            let name = item["name"].as_str().unwrap_or("Folder").to_string();
            result.push(CollectionItem::Folder {
                name,
                items: build_items_v5(children),
                source_url: None,
            });
        } else if item["method"].is_string() {
            // v5 HTTP requests use the same field names (method, url,
            // parameters, headers, body) as v4, so the same parser applies.
            let name = item["name"].as_str().unwrap_or("Request").to_string();
            if let Some(req) = parse_request(item, &name) {
                result.push(CollectionItem::Request(name, req));
            }
        }
        // Non-HTTP entries (gRPC, WebSocket, Socket.IO, MCP requests) don't
        // have a plain `method` string and are skipped — this app only
        // models plain HTTP requests today.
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
        _ => HttpMethod::GET,
    };

    let mut req = RequestState::new(method);
    req.name = name.to_string();
    req.url = request_val["url"].as_str().unwrap_or("").to_string();

    if let Some(params) = request_val["parameters"].as_array() {
        for p in params {
            if p["disabled"].as_bool() == Some(true) { continue; }
            let key = p["name"].as_str().unwrap_or("").to_string();
            let value = p["value"].as_str().unwrap_or("").to_string();
            if !key.is_empty() {
                req.params.push((key, value));
            }
        }
    }

    if let Some(headers) = request_val["headers"].as_array() {
        for h in headers {
            if h["disabled"].as_bool() == Some(true) { continue; }
            let key = h["name"].as_str().unwrap_or("").to_string();
            let value = h["value"].as_str().unwrap_or("").to_string();
            if !key.is_empty() {
                req.headers.push((key, value));
            }
        }
    }

    if let Some(body_val) = request_val.get("body") {
        if !body_val.is_null() {
            req.body = parse_body(body_val);
        }
    }

    Some(req)
}

fn parse_body(body_val: &Value) -> RequestBody {
    let mut body = RequestBody::default();
    match body_val["mimeType"].as_str().unwrap_or("") {
        "application/x-www-form-urlencoded" => {
            body.body_type = BodyType::UrlEncoded;
            if let Some(fields) = body_val["params"].as_array() {
                for f in fields {
                    if f["disabled"].as_bool() == Some(true) { continue; }
                    let key = f["name"].as_str().unwrap_or("").to_string();
                    let value = f["value"].as_str().unwrap_or("").to_string();
                    if !key.is_empty() {
                        body.url_encoded_fields.push((key, value));
                    }
                }
            }
        }
        "multipart/form-data" => {
            body.body_type = BodyType::Multipart;
            if let Some(fields) = body_val["params"].as_array() {
                for f in fields {
                    if f["disabled"].as_bool() == Some(true) { continue; }
                    let key = f["name"].as_str().unwrap_or("").to_string();
                    let value = f["value"].as_str().unwrap_or("").to_string();
                    let is_file = f["type"].as_str() == Some("file") || f["fileName"].is_string();
                    if !key.is_empty() {
                        body.multipart_fields.push(MultipartField { key, value, is_file });
                    }
                }
            }
        }
        "application/octet-stream" => {
            body.body_type = BodyType::Binary;
            body.binary_file_path = body_val["fileName"].as_str().unwrap_or("").to_string();
        }
        _ => {
            if let Some(text) = body_val["text"].as_str() {
                body.body_type = BodyType::Raw;
                body.raw_content = text.to_string();
            }
        }
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::models::{BodyType, CollectionItem};

    fn sample_export() -> &'static str {
        r#"{
          "_type": "export",
          "__export_format": 4,
          "__export_date": "2023-01-01T00:00:00.000Z",
          "__export_source": "insomnia.desktop.app:v2023.1.0",
          "resources": [
            {
              "_id": "wrk_1",
              "_type": "workspace",
              "name": "Test API"
            },
            {
              "_id": "fld_1",
              "_type": "request_group",
              "parentId": "wrk_1",
              "name": "auth",
              "metaSortKey": 0
            },
            {
              "_id": "req_1",
              "_type": "request",
              "parentId": "fld_1",
              "name": "Get token",
              "method": "POST",
              "url": "{{ _.baseUrl }}/auth/token",
              "headers": [
                { "name": "Content-Type", "value": "application/json" }
              ],
              "body": {
                "mimeType": "application/json",
                "text": "{\"username\": \"user\", \"password\": \"pass\"}"
              },
              "metaSortKey": 0
            },
            {
              "_id": "req_2",
              "_type": "request",
              "parentId": "wrk_1",
              "name": "List items",
              "method": "GET",
              "url": "{{ _.baseUrl }}/items",
              "parameters": [
                { "name": "page", "value": "1" },
                { "name": "size", "value": "20" }
              ],
              "metaSortKey": 1
            },
            {
              "_id": "env_1",
              "_type": "environment",
              "parentId": "wrk_1",
              "name": "Base Environment",
              "data": {}
            }
          ]
        }"#
    }

    #[test]
    fn test_is_insomnia_collection() {
        let v: Value = serde_json::from_str(sample_export()).unwrap();
        assert!(is_insomnia_collection(&v));
    }

    #[test]
    fn test_is_not_insomnia_postman() {
        let postman = r#"{"info": {"name": "Test", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"}, "item": []}"#;
        let v: Value = serde_json::from_str(postman).unwrap();
        assert!(!is_insomnia_collection(&v));
    }

    #[test]
    fn test_parse_folder_structure() {
        let result = parse_insomnia(sample_export()).unwrap();
        if let CollectionItem::Folder { name, items, .. } = result {
            assert_eq!(name, "Test API");
            assert_eq!(items.len(), 2);

            if let CollectionItem::Folder { name, items, .. } = &items[0] {
                assert_eq!(name, "auth");
                assert_eq!(items.len(), 1);
                if let CollectionItem::Request(req_name, req) = &items[0] {
                    assert_eq!(req_name, "Get token");
                    assert_eq!(req.url, "{{ _.baseUrl }}/auth/token");
                    assert_eq!(req.body.body_type, BodyType::Raw);
                    assert!(req.body.raw_content.contains("username"));
                    assert!(req.headers.iter().any(|(k, _)| k == "Content-Type"));
                } else {
                    panic!("expected Request");
                }
            } else {
                panic!("expected Folder 'auth'");
            }

            if let CollectionItem::Request(req_name, req) = &items[1] {
                assert_eq!(req_name, "List items");
                assert_eq!(req.url, "{{ _.baseUrl }}/items");
                assert!(req.params.iter().any(|(k, v)| k == "page" && v == "1"));
                assert!(req.params.iter().any(|(k, v)| k == "size" && v == "20"));
            } else {
                panic!("expected Request 'List items'");
            }
        } else {
            panic!("expected root Folder");
        }
    }

    #[test]
    fn test_disabled_header_and_param_skipped() {
        let content = r#"{
          "_type": "export",
          "__export_format": 4,
          "resources": [
            { "_id": "wrk_1", "_type": "workspace", "name": "T" },
            {
              "_id": "req_1",
              "_type": "request",
              "parentId": "wrk_1",
              "name": "req",
              "method": "GET",
              "url": "{{ _.baseUrl }}/test",
              "headers": [
                { "name": "X-Active", "value": "yes" },
                { "name": "X-Disabled", "value": "no", "disabled": true }
              ],
              "parameters": [
                { "name": "active", "value": "1" },
                { "name": "disabled", "value": "0", "disabled": true }
              ]
            }
          ]
        }"#;
        let result = parse_insomnia(content).unwrap();
        if let CollectionItem::Folder { items, .. } = result {
            if let CollectionItem::Request(_, req) = &items[0] {
                assert_eq!(req.headers.len(), 1);
                assert_eq!(req.headers[0].0, "X-Active");
                assert_eq!(req.params.len(), 1);
                assert_eq!(req.params[0].0, "active");
            } else { panic!("expected Request"); }
        } else { panic!("expected Folder"); }
    }

    #[test]
    fn test_no_workspace_falls_back_to_orphan_root() {
        let content = r#"{
          "_type": "export",
          "__export_format": 4,
          "resources": [
            {
              "_id": "req_1",
              "_type": "request",
              "parentId": "__WORKSPACE_ID__",
              "name": "Ping",
              "method": "GET",
              "url": "{{ _.baseUrl }}/ping"
            }
          ]
        }"#;
        let result = parse_insomnia(content).unwrap();
        if let CollectionItem::Folder { name, items, .. } = result {
            assert_eq!(name, "Imported Collection");
            assert_eq!(items.len(), 1);
            assert!(matches!(&items[0], CollectionItem::Request(n, _) if n == "Ping"));
        } else {
            panic!("expected root Folder");
        }
    }

    fn sample_v5_yaml() -> &'static str {
        r#"
type: collection.insomnia.rest/5.0
schema_version: "5.1"
name: Scratch Pad
meta:
  id: wrk_scratchpad
collection:
  - name: auth
    meta:
      id: fld_1
    children:
      - url: "{{ _.base_url }}/auth/token"
        name: Get token
        meta:
          id: req_1
        method: POST
        headers:
          - name: Content-Type
            value: application/json
        body:
          mimeType: application/json
          text: '{"username": "user", "password": "pass"}'
  - url: "{{ _.base_url }}/items"
    name: List items
    meta:
      id: req_2
    method: GET
    parameters:
      - name: page
        value: "1"
      - name: size
        value: "20"
      - name: hidden
        value: "0"
        disabled: true
"#
    }

    #[test]
    fn test_is_insomnia_collection_v5_yaml() {
        let v: Value = parse_json_or_yaml(sample_v5_yaml()).unwrap();
        assert!(is_insomnia_collection(&v));
    }

    #[test]
    fn test_parse_insomnia_v5_yaml_folder_structure() {
        let result = parse_insomnia(sample_v5_yaml()).unwrap();
        if let CollectionItem::Folder { name, items, .. } = result {
            assert_eq!(name, "Scratch Pad");
            assert_eq!(items.len(), 2);

            if let CollectionItem::Folder { name, items, .. } = &items[0] {
                assert_eq!(name, "auth");
                assert_eq!(items.len(), 1);
                if let CollectionItem::Request(req_name, req) = &items[0] {
                    assert_eq!(req_name, "Get token");
                    assert_eq!(req.url, "{{ _.base_url }}/auth/token");
                    assert_eq!(req.body.body_type, BodyType::Raw);
                    assert!(req.body.raw_content.contains("username"));
                    assert!(req.headers.iter().any(|(k, _)| k == "Content-Type"));
                } else {
                    panic!("expected Request");
                }
            } else {
                panic!("expected Folder 'auth'");
            }

            if let CollectionItem::Request(req_name, req) = &items[1] {
                assert_eq!(req_name, "List items");
                assert_eq!(req.url, "{{ _.base_url }}/items");
                assert_eq!(req.params.len(), 2);
                assert!(req.params.iter().any(|(k, v)| k == "page" && v == "1"));
                assert!(req.params.iter().any(|(k, v)| k == "size" && v == "20"));
            } else {
                panic!("expected Request 'List items'");
            }
        } else {
            panic!("expected root Folder");
        }
    }
}
