use crate::format::parse_json_or_yaml;
use crate::models::{
    ApiKeyLocation, AuthConfig, AuthType, BodyType, CollectionItem, EnvVariable, Environment,
    HttpMethod, KeyValue, MultipartField, RequestBody, RequestState,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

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

pub fn parse_insomnia(content: &str) -> Result<(CollectionItem, Vec<Environment>), String> {
    let v: Value = parse_json_or_yaml(content)?;

    if is_insomnia_v5(&v) {
        let environments = parse_environments_v5(&v);
        let mut known = known_variable_names(&environments);
        folder_variable_names(&v, &mut known);
        let environments = rewrite_environment_templates(environments, &known);
        let collection = parse_insomnia_v5(&v, &known)?;
        return Ok((collection, environments));
    }

    let resources = v["resources"]
        .as_array()
        .ok_or_else(|| "No 'resources' array found in Insomnia export".to_string())?;

    let workspace = resources
        .iter()
        .find(|r| r["_type"].as_str() == Some("workspace"));
    let title = workspace
        .and_then(|w| w["name"].as_str())
        .unwrap_or("Imported Collection")
        .to_string();

    let ids: HashSet<&str> = resources.iter().filter_map(|r| r["_id"].as_str()).collect();
    let root_id = workspace
        .and_then(|w| w["_id"].as_str())
        .or_else(|| {
            resources
                .iter()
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

    let environments = parse_environments_v4(resources);
    let mut known = known_variable_names(&environments);
    folder_variable_names(&v, &mut known);
    let environments = rewrite_environment_templates(environments, &known);
    let items = build_items(root_id, &children, &known);

    Ok((
        CollectionItem::Folder {
            name: title,
            items,
            source_url: None,
            variables: vec![],
            auth: Default::default(),
            path: None,
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        },
        environments,
    ))
}

/// Flattens a `data` object's scalar values into a plain string map. Insomnia
/// stores environment variables as arbitrary JSON, but this app's variables
/// are all strings.
fn flatten_data_object(data: &Value) -> HashMap<String, String> {
    data.as_object()
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, v)| {
                    let value = match v {
                        Value::String(s) => s.clone(),
                        Value::Number(_) | Value::Bool(_) => v.to_string(),
                        _ => return None,
                    };
                    Some((k.clone(), value))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Insomnia v4 (flat `resources` array) environments: a base `environment`
/// resource plus zero or more child `environment` resources (Insomnia's
/// "sub-environments") whose `parentId` points at the base. Each returned
/// `Environment` is base vars merged with one sub-environment's vars, so it
/// resolves standalone even though this app's model has no inheritance. A
/// base with no sub-environments becomes one `Environment` on its own.
fn parse_environments_v4(resources: &[Value]) -> Vec<Environment> {
    let envs: Vec<&Value> = resources
        .iter()
        .filter(|r| r["_type"].as_str() == Some("environment"))
        .collect();
    let env_ids: HashSet<&str> = envs.iter().filter_map(|e| e["_id"].as_str()).collect();

    let mut result = Vec::new();
    for env in &envs {
        let parent_id = env["parentId"].as_str().unwrap_or("");
        if env_ids.contains(parent_id) {
            continue; // a sub-environment; handled below via its parent
        }
        let base_vars = flatten_data_object(&env["data"]);
        let root_id = env["_id"].as_str().unwrap_or("");
        let children: Vec<&&Value> = envs
            .iter()
            .filter(|c| c["parentId"].as_str() == Some(root_id))
            .collect();

        if children.is_empty() {
            if !base_vars.is_empty() {
                result.push(Environment::from_map(
                    env["name"].as_str().unwrap_or("Base Environment"),
                    base_vars,
                ));
            }
        } else {
            for child in children {
                let mut variables = base_vars.clone();
                variables.extend(flatten_data_object(&child["data"]));
                result.push(Environment::from_map(
                    child["name"].as_str().unwrap_or("Environment"),
                    variables,
                ));
            }
        }
    }
    result
}

/// Insomnia v5 (YAML) environments: a single top-level `environments` object
/// (`data` + `subEnvironments`), following the same base+sub merge rule as
/// `parse_environments_v4`.
fn parse_environments_v5(v: &Value) -> Vec<Environment> {
    let env = &v["environments"];
    if env.is_null() {
        return Vec::new();
    }
    let base_vars = flatten_data_object(&env["data"]);

    match env["subEnvironments"].as_array() {
        Some(subs) if !subs.is_empty() => subs
            .iter()
            .map(|sub| {
                let mut variables = base_vars.clone();
                variables.extend(flatten_data_object(&sub["data"]));
                Environment::from_map(sub["name"].as_str().unwrap_or("Environment"), variables)
            })
            .collect(),
        _ => {
            if base_vars.is_empty() {
                Vec::new()
            } else {
                vec![Environment::from_map(
                    env["name"].as_str().unwrap_or("Base Environment"),
                    base_vars,
                )]
            }
        }
    }
}

/// Adds the names of the folders' own variables (a folder's `environment`)
/// anywhere in the export to `known`.
fn folder_variable_names(v: &Value, known: &mut HashSet<String>) {
    match v {
        Value::Object(obj) => {
            let is_folder = obj.get("_type").and_then(Value::as_str) == Some("request_group")
                || obj.get("children").is_some_and(Value::is_array);
            if is_folder {
                if let Some(env) = obj.get("environment").and_then(Value::as_object) {
                    known.extend(env.keys().cloned());
                }
            }
            obj.values()
                .for_each(|child| folder_variable_names(child, known));
        }
        Value::Array(list) => list
            .iter()
            .for_each(|child| folder_variable_names(child, known)),
        _ => {}
    }
}

fn known_variable_names(environments: &[Environment]) -> HashSet<String> {
    environments
        .iter()
        .flat_map(|e| e.variables.iter().map(|v| v.key.clone()))
        .collect()
}

/// Environment variable values can themselves reference other declared
/// variables (e.g. `base_url: "{{ _.scheme }}://{{ _.host }}"`) using
/// Insomnia's `_.` syntax, same as request fields — rewrite those too.
fn rewrite_environment_templates(
    environments: Vec<Environment>,
    known: &HashSet<String>,
) -> Vec<Environment> {
    environments
        .into_iter()
        .map(|mut env| {
            for var in env.variables.iter_mut() {
                var.initial_value = rewrite_template_refs(&var.initial_value, known);
            }
            env
        })
        .collect()
}

/// Rewrites Insomnia's own template syntax (`{{ _.name }}`, referencing that
/// request's active environment) into this app's syntax: `{{name}}` when
/// `name` is a declared environment variable, or `{name}` — our path-param
/// syntax — when it isn't declared anywhere. Insomnia collections converted
/// from OpenAPI specs use exactly this undeclared-variable pattern to stand
/// in for path parameters, since Insomnia has no first-class path-param UI
/// in this export format.
fn rewrite_template_refs(text: &str, known: &HashSet<String>) -> String {
    static RE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| {
        regex::Regex::new(r"\{\{\s*_\.([A-Za-z0-9_]+)\s*\}\}").unwrap()
    });
    RE.replace_all(text, |caps: &regex::Captures| {
        let name = &caps[1];
        if known.contains(name) {
            format!("{{{{{}}}}}", name)
        } else {
            format!("{{{}}}", name)
        }
    })
    .to_string()
}

fn rewrite_request_templates(req: &mut RequestState, known: &HashSet<String>) {
    req.url = rewrite_template_refs(&req.url, known);
    for row in req.params.iter_mut().chain(req.headers.iter_mut()) {
        row.value = rewrite_template_refs(&row.value, known);
    }
    req.body.raw_content = rewrite_template_refs(&req.body.raw_content, known);
    req.body.graphql_query = rewrite_template_refs(&req.body.graphql_query, known);
    req.body.graphql_variables = rewrite_template_refs(&req.body.graphql_variables, known);
    req.body.binary_file_path = rewrite_template_refs(&req.body.binary_file_path, known);
    for field in req.body.multipart_fields.iter_mut() {
        field.value = rewrite_template_refs(&field.value, known);
    }
    for row in req.body.url_encoded_fields.iter_mut() {
        row.value = rewrite_template_refs(&row.value, known);
    }
    rewrite_auth_templates(&mut req.auth, known);
}

fn build_items(
    parent_id: &str,
    children: &HashMap<&str, Vec<&Value>>,
    known: &HashSet<String>,
) -> Vec<CollectionItem> {
    let mut result = Vec::new();
    if let Some(list) = children.get(parent_id) {
        for item in list {
            match item["_type"].as_str() {
                Some("request_group") => {
                    let name = item["name"].as_str().unwrap_or("Folder").to_string();
                    let id = item["_id"].as_str().unwrap_or("");
                    result.push(folder(item, name, build_items(id, children, known), known));
                }
                Some("request") => {
                    let name = item["name"].as_str().unwrap_or("Request").to_string();
                    if let Some(mut req) = parse_request(item, &name) {
                        rewrite_request_templates(&mut req, known);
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
fn parse_insomnia_v5(v: &Value, known: &HashSet<String>) -> Result<CollectionItem, String> {
    let title = v["name"]
        .as_str()
        .unwrap_or("Imported Collection")
        .to_string();
    let items = v["collection"]
        .as_array()
        .map(|arr| build_items_v5(arr, known))
        .unwrap_or_default();

    Ok(CollectionItem::Folder {
        name: title,
        items,
        source_url: None,
        variables: vec![],
        auth: Default::default(),
        path: None,
        scripts: Default::default(),
        headers: Vec::new(),
        description: String::new(),
    })
}

fn build_items_v5(list: &[Value], known: &HashSet<String>) -> Vec<CollectionItem> {
    let mut result = Vec::new();
    for item in list {
        if let Some(children) = item["children"].as_array() {
            let name = item["name"].as_str().unwrap_or("Folder").to_string();
            result.push(folder(item, name, build_items_v5(children, known), known));
        } else if item["method"].is_string() {
            // v5 HTTP requests use the same field names (method, url,
            // parameters, headers, body) as v4, so the same parser applies.
            let name = item["name"].as_str().unwrap_or("Request").to_string();
            if let Some(mut req) = parse_request(item, &name) {
                rewrite_request_templates(&mut req, known);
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
        "HEAD" => HttpMethod::HEAD,
        "OPTIONS" => HttpMethod::OPTIONS,
        _ => HttpMethod::GET,
    };

    let mut req = RequestState::new(method);
    req.name = name.to_string();
    req.description = insomnia_description(request_val);
    req.url = request_val["url"].as_str().unwrap_or("").to_string();

    if let Some(params) = request_val["parameters"].as_array() {
        for p in params {
            if let Some(row) = insomnia_row(p) {
                req.params.push(row);
            }
        }
    }

    if let Some(headers) = request_val["headers"].as_array() {
        for h in headers {
            if let Some(row) = insomnia_row(h) {
                req.headers.push(row);
            }
        }
    }

    if let Some(body_val) = request_val.get("body") {
        if !body_val.is_null() {
            req.body = parse_body(body_val);
        }
    }

    // No authentication: the request inherits its folder's.
    if let Some(auth) = insomnia_auth(&request_val["authentication"]) {
        req.auth = auth;
    }

    Some(req)
}

/// A folder (`request_group`) with its own variables, auth and headers.
fn folder(
    item: &Value,
    name: String,
    items: Vec<CollectionItem>,
    known: &HashSet<String>,
) -> CollectionItem {
    let mut variables: Vec<EnvVariable> = flatten_data_object(&item["environment"])
        .into_iter()
        .map(|(key, value)| EnvVariable::new(key, rewrite_template_refs(&value, known)))
        .collect();
    variables.sort_by(|a, b| a.key.cmp(&b.key));
    let mut auth = insomnia_auth(&item["authentication"]).unwrap_or_default();
    rewrite_auth_templates(&mut auth, known);
    let headers = item["headers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(insomnia_row)
        .map(|mut row| {
            row.key = rewrite_template_refs(&row.key, known);
            row.value = rewrite_template_refs(&row.value, known);
            row
        })
        .collect();
    CollectionItem::Folder {
        name,
        items,
        source_url: None,
        variables,
        auth,
        path: None,
        scripts: Default::default(),
        headers,
        description: insomnia_description(item),
    }
}

/// An Insomnia item's notes: `description`, or v5's `meta.description`.
fn insomnia_description(item: &Value) -> String {
    item["description"]
        .as_str()
        .or_else(|| item["meta"]["description"].as_str())
        .unwrap_or("")
        .to_string()
}

/// Insomnia's `authentication` object, for the kinds Velvet has. `None`
/// when there is none, or it is turned off, so a request inherits.
fn insomnia_auth(auth: &Value) -> Option<AuthConfig> {
    if auth["disabled"].as_bool() == Some(true) {
        return None;
    }
    let text = |key: &str| auth[key].as_str().unwrap_or("").to_string();
    let mut out = AuthConfig::default();
    match auth["type"].as_str()? {
        "bearer" => {
            out.auth_type = AuthType::Bearer;
            out.bearer_token = text("token");
        }
        "basic" => {
            out.auth_type = AuthType::Basic;
            out.basic_username = text("username");
            out.basic_password = text("password");
        }
        "apikey" => {
            out.auth_type = AuthType::ApiKey;
            out.api_key_name = text("key");
            out.api_key_value = text("value");
            if auth["addTo"].as_str() == Some("queryParams") {
                out.api_key_in = ApiKeyLocation::Query;
            }
        }
        "none" => {}
        _ => return None,
    }
    Some(out)
}

fn rewrite_auth_templates(auth: &mut AuthConfig, known: &HashSet<String>) {
    for field in [
        &mut auth.bearer_token,
        &mut auth.basic_username,
        &mut auth.basic_password,
        &mut auth.api_key_name,
        &mut auth.api_key_value,
    ] {
        *field = rewrite_template_refs(field, known);
    }
}

/// One Insomnia name/value row, turned-off rows included. Rows with no
/// name are skipped.
fn insomnia_row(row: &Value) -> Option<KeyValue> {
    let key = row["name"].as_str().unwrap_or("").to_string();
    if key.is_empty() {
        return None;
    }
    Some(KeyValue {
        key,
        value: row["value"].as_str().unwrap_or("").to_string(),
        enabled: row["disabled"].as_bool() != Some(true),
        description: row["description"].as_str().unwrap_or("").to_string(),
    })
}

fn parse_body(body_val: &Value) -> RequestBody {
    let mut body = RequestBody::default();
    match body_val["mimeType"].as_str().unwrap_or("") {
        // Insomnia keeps a GraphQL body as `{"query": ..., "variables": {...}}`.
        "application/graphql" => {
            let text = body_val["text"].as_str().unwrap_or("");
            // A body that picks one of several operations by name stays raw
            // JSON, since a GraphQL body has no operation name.
            let parsed = serde_json::from_str::<Value>(text).ok().filter(|json| {
                json["operationName"]
                    .as_str()
                    .is_none_or(|name| name.is_empty())
            });
            match parsed {
                Some(json) => {
                    body.body_type = BodyType::GraphQL;
                    body.graphql_query = json["query"].as_str().unwrap_or("").to_string();
                    body.graphql_variables = match &json["variables"] {
                        Value::Null => String::new(),
                        Value::Object(o) if o.is_empty() => String::new(),
                        other => serde_json::to_string_pretty(other).unwrap_or_default(),
                    };
                }
                None => {
                    body.body_type = BodyType::Raw;
                    body.raw_content = text.to_string();
                }
            }
        }
        "application/x-www-form-urlencoded" => {
            body.body_type = BodyType::UrlEncoded;
            if let Some(fields) = body_val["params"].as_array() {
                for f in fields {
                    if let Some(row) = insomnia_row(f) {
                        body.url_encoded_fields.push(row);
                    }
                }
            }
        }
        "multipart/form-data" => {
            body.body_type = BodyType::Multipart;
            if let Some(fields) = body_val["params"].as_array() {
                for f in fields {
                    if let Some(row) = insomnia_row(f) {
                        let is_file =
                            f["type"].as_str() == Some("file") || f["fileName"].is_string();
                        let value = match (is_file, f["fileName"].as_str()) {
                            (true, Some(file)) if row.value.is_empty() => file.to_string(),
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
    use crate::models::{BodyType, CollectionItem};

    #[test]
    fn graphql_bodies_get_their_templates_rewritten() {
        let mut req = RequestState::new(crate::models::HttpMethod::POST);
        req.body = parse_body(&serde_json::json!({
            "mimeType": "application/graphql",
            "text": r#"{"query":"query { me }","variables":{"id":"{{ _.userId }}"}}"#,
        }));
        let known: HashSet<String> = ["userId".to_string()].into_iter().collect();
        rewrite_request_templates(&mut req, &known);
        assert!(req.body.graphql_variables.contains("{{userId}}"));
    }

    #[test]
    fn a_graphql_body_with_an_operation_name_stays_raw() {
        let body = parse_body(&serde_json::json!({
            "mimeType": "application/graphql",
            "text": r#"{"query":"query A { a } query B { b }","operationName":"B"}"#,
        }));
        assert_eq!(body.body_type, BodyType::Raw);
        assert!(body.raw_content.contains("\"operationName\":\"B\""));
        let body = parse_body(&serde_json::json!({
            "mimeType": "application/graphql",
            "text": r#"{"query":"{ a }","operationName":""}"#,
        }));
        assert_eq!(body.body_type, BodyType::GraphQL);
        assert_eq!(body.graphql_query, "{ a }");
    }

    #[test]
    fn rewrite_template_refs_converts_known_var_to_double_brace() {
        let known: HashSet<String> = ["base_url".to_string()].into_iter().collect();
        assert_eq!(
            rewrite_template_refs("{{ _.base_url }}/api", &known),
            "{{base_url}}/api"
        );
    }

    #[test]
    fn rewrite_template_refs_converts_unknown_var_to_path_param() {
        let known: HashSet<String> = HashSet::new();
        assert_eq!(rewrite_template_refs("{{ _.id }}", &known), "{id}");
    }

    #[test]
    fn rewrite_template_refs_handles_multiple_tokens_mixed_known() {
        let known: HashSet<String> = ["base_url".to_string()].into_iter().collect();
        assert_eq!(
            rewrite_template_refs("{{ _.base_url }}/api/classes/{{ _.id }}", &known),
            "{{base_url}}/api/classes/{id}"
        );
    }

    #[test]
    fn rewrite_template_refs_leaves_plain_double_brace_untouched() {
        let known: HashSet<String> = HashSet::new();
        assert_eq!(
            rewrite_template_refs("{{ existing }}", &known),
            "{{ existing }}"
        );
    }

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
        let (result, environments) = parse_insomnia(sample_export()).unwrap();
        // The fixture's environment resource has empty `data`, so `baseUrl`
        // is never declared anywhere: it's rewritten as a path param, and no
        // Environment is imported for it.
        assert!(environments.is_empty());
        if let CollectionItem::Folder { name, items, .. } = result {
            assert_eq!(name, "Test API");
            assert_eq!(items.len(), 2);

            if let CollectionItem::Folder { name, items, .. } = &items[0] {
                assert_eq!(name, "auth");
                assert_eq!(items.len(), 1);
                if let CollectionItem::Request(req_name, req) = &items[0] {
                    assert_eq!(req_name, "Get token");
                    assert_eq!(req.url, "{baseUrl}/auth/token");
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
                assert_eq!(req.url, "{baseUrl}/items");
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
    fn test_parse_insomnia_v4_imports_environment_and_rewrites_known_var() {
        let content = r#"{
          "_type": "export",
          "__export_format": 4,
          "resources": [
            { "_id": "wrk_1", "_type": "workspace", "name": "T" },
            {
              "_id": "req_1",
              "_type": "request",
              "parentId": "wrk_1",
              "name": "Get class",
              "method": "GET",
              "url": "{{ _.base_url }}/api/classes/{{ _.id }}"
            },
            {
              "_id": "env_1",
              "_type": "environment",
              "parentId": "wrk_1",
              "name": "Base Environment",
              "data": { "base_url": "https://api.example.com" }
            }
          ]
        }"#;
        let (result, environments) = parse_insomnia(content).unwrap();
        assert_eq!(environments.len(), 1);
        assert_eq!(environments[0].name, "Base Environment");
        assert_eq!(
            environments[0].value_of("base_url"),
            Some("https://api.example.com")
        );

        if let CollectionItem::Folder { items, .. } = result {
            if let CollectionItem::Request(_, req) = &items[0] {
                // Known var keeps our app's `{{name}}` syntax; the undeclared
                // `id` becomes a path param instead of an unresolvable var.
                assert_eq!(req.url, "{{base_url}}/api/classes/{id}");
            } else {
                panic!("expected Request");
            }
        } else {
            panic!("expected Folder");
        }
    }

    #[test]
    fn test_parse_insomnia_v4_sub_environment_merges_base_vars() {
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
              "url": "{{ _.base_url }}"
            },
            {
              "_id": "env_1",
              "_type": "environment",
              "parentId": "wrk_1",
              "name": "Base Environment",
              "data": { "base_url": "{{ _.scheme }}://{{ _.host }}" }
            },
            {
              "_id": "env_2",
              "_type": "environment",
              "parentId": "env_1",
              "name": "Production",
              "data": { "scheme": "https", "host": "api.example.com" }
            }
          ]
        }"#;
        let (_, environments) = parse_insomnia(content).unwrap();
        assert_eq!(environments.len(), 1);
        assert_eq!(environments[0].name, "Production");
        assert_eq!(environments[0].value_of("scheme"), Some("https"));
        assert_eq!(environments[0].value_of("host"), Some("api.example.com"));
        // The sub-environment's merged copy also carries the base var, so it
        // resolves standalone even though our model has no inheritance. Its
        // own `_.scheme`/`_.host` refs are known vars too, so they're
        // rewritten the same as request fields are.
        assert_eq!(
            environments[0].value_of("base_url"),
            Some("{{scheme}}://{{host}}")
        );
    }

    #[test]
    fn test_disabled_header_and_param_kept_off() {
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
        let (result, _environments) = parse_insomnia(content).unwrap();
        if let CollectionItem::Folder { items, .. } = result {
            if let CollectionItem::Request(_, req) = &items[0] {
                assert_eq!(req.headers.len(), 2);
                assert_eq!(req.headers[0].key, "X-Active");
                assert!(!req.headers[1].enabled);
                assert_eq!(req.params.len(), 2);
                assert_eq!(req.params[0].key, "active");
                assert!(!req.params[1].enabled);
            } else {
                panic!("expected Request");
            }
        } else {
            panic!("expected Folder");
        }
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
        let (result, _environments) = parse_insomnia(content).unwrap();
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
        let (result, environments) = parse_insomnia(sample_v5_yaml()).unwrap();
        // No `environments:` block in this fixture, so `base_url` is
        // undeclared and rewritten as a path param.
        assert!(environments.is_empty());
        if let CollectionItem::Folder { name, items, .. } = result {
            assert_eq!(name, "Scratch Pad");
            assert_eq!(items.len(), 2);

            if let CollectionItem::Folder { name, items, .. } = &items[0] {
                assert_eq!(name, "auth");
                assert_eq!(items.len(), 1);
                if let CollectionItem::Request(req_name, req) = &items[0] {
                    assert_eq!(req_name, "Get token");
                    assert_eq!(req.url, "{base_url}/auth/token");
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
                assert_eq!(req.url, "{base_url}/items");
                assert_eq!(req.params.len(), 3);
                assert!(req.params.iter().any(|r| r.key == "hidden" && !r.enabled));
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

    fn sample_v5_yaml_with_environments() -> &'static str {
        r#"
type: collection.insomnia.rest/5.0
schema_version: "5.1"
name: Scratch Pad
meta:
  id: wrk_scratchpad
collection:
  - url: "{{ _.base_url }}/api/classes/{{ _.id }}"
    name: Get class
    meta:
      id: req_1
    method: GET
environments:
  name: Base Environment
  meta:
    id: env_base
  data:
    base_url: "{{ _.scheme }}://{{ _.host }}"
  subEnvironments:
    - name: Production
      meta:
        id: env_prod
      data:
        scheme: https
        host: api.example.com
"#
    }

    #[test]
    fn test_parse_insomnia_v5_imports_sub_environment_and_rewrites_known_var() {
        let (result, environments) = parse_insomnia(sample_v5_yaml_with_environments()).unwrap();
        assert_eq!(environments.len(), 1);
        assert_eq!(environments[0].name, "Production");
        assert_eq!(environments[0].value_of("scheme"), Some("https"));
        assert_eq!(environments[0].value_of("host"), Some("api.example.com"));
        assert_eq!(
            environments[0].value_of("base_url"),
            Some("{{scheme}}://{{host}}")
        );

        if let CollectionItem::Folder { items, .. } = result {
            if let CollectionItem::Request(_, req) = &items[0] {
                assert_eq!(req.url, "{{base_url}}/api/classes/{id}");
            } else {
                panic!("expected Request");
            }
        } else {
            panic!("expected root Folder");
        }
    }

    #[test]
    fn folders_keep_their_auth_variables_and_headers() {
        let content = r#"{
          "_type": "export",
          "__export_format": 4,
          "resources": [
            { "_id": "wrk_1", "_type": "workspace", "name": "T" },
            {
              "_id": "fld_1",
              "_type": "request_group",
              "parentId": "wrk_1",
              "name": "Admin",
              "environment": { "role": "admin" },
              "authentication": { "type": "bearer", "token": "{{ _.role }}-token" },
              "headers": [{ "name": "X-Team", "value": "{{ _.role }}" }]
            },
            {
              "_id": "req_1",
              "_type": "request",
              "parentId": "fld_1",
              "name": "List",
              "method": "GET",
              "url": "https://x.dev/users",
              "authentication": {}
            },
            {
              "_id": "req_2",
              "_type": "request",
              "parentId": "fld_1",
              "name": "Own",
              "method": "GET",
              "url": "https://x.dev/me",
              "authentication": { "type": "basic", "username": "u", "password": "p" }
            }
          ]
        }"#;
        let (result, _) = parse_insomnia(content).unwrap();
        let CollectionItem::Folder { items, .. } = result else {
            panic!()
        };
        let CollectionItem::Folder {
            variables,
            auth,
            headers,
            items,
            ..
        } = &items[0]
        else {
            panic!()
        };
        assert_eq!(variables[0].key, "role");
        assert_eq!(auth.auth_type, AuthType::Bearer);
        assert_eq!(auth.bearer_token, "{{role}}-token");
        assert_eq!(headers, &vec![("X-Team", "{{role}}")]);
        let CollectionItem::Request(_, list) = &items[0] else {
            panic!()
        };
        assert_eq!(list.auth.auth_type, AuthType::Inherit);
        let CollectionItem::Request(_, own) = &items[1] else {
            panic!()
        };
        assert_eq!(own.auth.auth_type, AuthType::Basic);
    }
}
