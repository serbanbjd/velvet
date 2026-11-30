use crate::models::{
    ApiKeyLocation, AuthConfig, AuthType, BodyType, CollectionItem, EnvVariable, HttpMethod,
    MultipartField, RequestBody, RequestState,
};
use serde_json::Value;
use std::collections::BTreeMap;

struct FolderBuilder {
    name: String,
    subfolders: BTreeMap<String, FolderBuilder>,
    requests: Vec<CollectionItem>,
}

impl FolderBuilder {
    fn new(name: String) -> Self {
        Self {
            name,
            subfolders: BTreeMap::new(),
            requests: Vec::new(),
        }
    }

    fn get_or_create_subfolder(&mut self, name: &str) -> &mut FolderBuilder {
        self.subfolders
            .entry(name.to_string())
            .or_insert_with(|| FolderBuilder::new(name.to_string()))
    }

    fn build(self, source_url: Option<String>) -> CollectionItem {
        let mut items = Vec::new();
        for (_, sub) in self.subfolders {
            items.push(sub.build(None));
        }
        for req in self.requests {
            items.push(req);
        }
        CollectionItem::Folder {
            name: self.name,
            items,
            source_url,
            variables: vec![],
            auth: Default::default(),
            path: None,
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        }
    }
}

pub fn parse_openapi(content: &str, source_url: Option<String>) -> Result<CollectionItem, String> {
    let v: Value = parse_openapi_document(content)?;

    let title = v["info"]["title"]
        .as_str()
        .unwrap_or("Imported Collection")
        .to_string();
    let mut root_builder = FolderBuilder::new(title);
    // The document's `security` applies to every operation. Specs that only
    // set it per operation get the most common one as the collection auth.
    let document_auth = spec_auth(&v, &v["security"]);
    let derived_auth = document_auth.is_none();
    let collection_auth = document_auth.or_else(|| most_common_operation_auth(&v));

    if let Some(paths) = v["paths"].as_object() {
        for (path, methods) in paths {
            let methods_obj = match methods.as_object() {
                Some(obj) => obj,
                None => continue,
            };

            let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

            for (method_name, op_details) in methods_obj {
                if method_name == "parameters" {
                    continue;
                }

                let method_name_lower = method_name.to_lowercase();
                let method = match method_name_lower.as_str() {
                    "get" => HttpMethod::GET,
                    "post" => HttpMethod::POST,
                    "put" => HttpMethod::PUT,
                    "delete" => HttpMethod::DELETE,
                    "patch" => HttpMethod::PATCH,
                    "head" => HttpMethod::HEAD,
                    "options" => HttpMethod::OPTIONS,
                    _ => continue,
                };

                let summary = request_name(op_details, &method_name_lower, path);

                let mut request = RequestState::new(method.clone());
                request.name = summary.clone();
                request.url = format!("{{{{baseUrl}}}}{}", path);
                request.description = op_details["description"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                // An operation's own `security` overrides the document's; one
                // that matches it (or has none) inherits the collection auth.
                let own = if op_details.get("security").is_some() {
                    spec_auth(&v, &op_details["security"])
                } else if derived_auth {
                    None // no document-level security: this operation is open
                } else {
                    collection_auth.clone()
                };
                if collection_auth.is_some() && own != collection_auth {
                    request.auth = own.unwrap_or_default();
                }

                // Collect all parameters (path-level then operation-level)
                let mut all_params: Vec<&Value> = Vec::new();
                if let Some(path_params) = methods["parameters"].as_array() {
                    all_params.extend(path_params.iter());
                }
                if let Some(op_params) = op_details["parameters"].as_array() {
                    all_params.extend(op_params.iter());
                }

                let mut form_data: Vec<(String, String, bool)> = Vec::new();
                let mut body_schema: Option<&Value> = None;

                for param in &all_params {
                    let name = param["name"].as_str().unwrap_or("").to_string();
                    if name.is_empty() {
                        continue;
                    }

                    let location = param["in"].as_str().unwrap_or("query");
                    let required = param["required"].as_bool().unwrap_or(location == "path");
                    let example = param["example"]
                        .as_str()
                        .or_else(|| param["schema"]["default"].as_str())
                        .or_else(|| param["schema"]["example"].as_str())
                        .or_else(|| param["default"].as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_default();

                    // An optional query or header parameter with no example is
                    // left out: saved with an empty value, it would be sent
                    // as `name=` on every run.
                    let skip_empty = !required && example.is_empty();
                    match location {
                        "query" if !skip_empty => request.params.push((name, example).into()),
                        "header" if !skip_empty => request.headers.push((name, example).into()),
                        "formData" => {
                            let is_file = param["type"].as_str() == Some("file");
                            form_data.push((name, example, is_file));
                        }
                        "body" => body_schema = Some(&param["schema"]),
                        _ => {}
                    }
                }

                // Build body — OpenAPI 3.0 requestBody takes priority, then Swagger 2.0 body param
                if let Some(request_body) = op_details["requestBody"].as_object() {
                    if let Some(content_obj) = request_body["content"].as_object() {
                        let content_types = [
                            "application/json",
                            "application/x-www-form-urlencoded",
                            "multipart/form-data",
                            "text/plain",
                        ];
                        for ct in content_types {
                            if let Some(media_type) = content_obj.get(ct) {
                                request.body = extract_body_from_media_type(ct, media_type, &v);
                                if request.body.body_type != BodyType::None {
                                    request.headers.push(("Content-Type", ct).into());
                                    break;
                                }
                            }
                        }
                    }
                } else if let Some(schema) = body_schema {
                    // Swagger 2.0 body parameter
                    let ct = swagger_content_type(op_details, &v);
                    request.body.body_type = BodyType::Raw;
                    request.body.raw_content =
                        extract_raw_body_from_schema(schema, &v).unwrap_or_default();
                    if !request.body.raw_content.is_empty() {
                        request.headers.push(("Content-Type", ct).into());
                    }
                } else if !form_data.is_empty() {
                    // formData parameters → URL-encoded body
                    let ct = swagger_content_type(op_details, &v);
                    if ct == "multipart/form-data" {
                        request.body.body_type = BodyType::Multipart;
                        for (name, val, is_file) in form_data {
                            request.body.multipart_fields.push(MultipartField {
                                key: name,
                                value: val,
                                is_file,
                                enabled: true,
                                description: String::new(),
                            });
                        }
                    } else {
                        request.body.body_type = BodyType::UrlEncoded;
                        request.body.url_encoded_fields = form_data
                            .into_iter()
                            .map(|(n, v, _)| (n, v).into())
                            .collect();
                    }
                    request.headers.push(("Content-Type", ct).into());
                }

                // Tagged operations go in one folder per tag, the way the
                // spec's own docs group them; untagged ones follow their path.
                let mut current = &mut root_builder;
                match op_details["tags"][0].as_str() {
                    Some(tag) => current = current.get_or_create_subfolder(tag),
                    None => {
                        for segment in &segments {
                            current = current.get_or_create_subfolder(segment);
                        }
                    }
                }
                let unique = unique_request_name(&current.requests, &summary);
                request.name = unique.clone();
                current
                    .requests
                    .push(CollectionItem::Request(unique, request));
            }
        }
    }

    let base_url = openapi_base_url(&v, source_url.as_deref());
    let mut collection = root_builder.build(source_url);
    if let (Some(spec_auth), CollectionItem::Folder { auth, .. }) =
        (collection_auth, &mut collection)
    {
        *auth = spec_auth;
    }
    if let (Some(base_url), CollectionItem::Folder { variables, .. }) = (base_url, &mut collection)
    {
        variables.push(EnvVariable::new("baseUrl", base_url));
    }
    Ok(collection)
}

/// A readable request name: the summary, else the operationId turned into
/// words (`get_user_by_id` -> "Get user by id"), else "GET /path".
fn request_name(op: &Value, method: &str, path: &str) -> String {
    if let Some(summary) = op["summary"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return summary.to_string();
    }
    if let Some(id) = op["operationId"].as_str().filter(|s| !s.is_empty()) {
        return humanize_identifier(id);
    }
    format!("{} {}", method.to_uppercase(), path)
}

/// `get_user_by_id`, `getUserById` or `get-user-by-id` -> "Get user by id".
fn humanize_identifier(id: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut previous_lower = false;
    for c in id.chars() {
        if c == '_' || c == '-' || c == ' ' || c == '.' {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            previous_lower = false;
            continue;
        }
        if c.is_uppercase() && previous_lower && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        previous_lower = c.is_lowercase() || c.is_ascii_digit();
        current.extend(c.to_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    let mut name = words.join(" ");
    if let Some(first) = name.get(..1) {
        name = first.to_uppercase() + &name[1..];
    }
    name
}

/// `name`, or `name (2)`, `name (3)`... if a request in the folder has it.
fn unique_request_name(existing: &[CollectionItem], name: &str) -> String {
    let taken = |candidate: &str| {
        existing
            .iter()
            .any(|item| matches!(item, CollectionItem::Request(n, _) if n == candidate))
    };
    if !taken(name) {
        return name.to_string();
    }
    (2..)
        .map(|i| format!("{} ({})", name, i))
        .find(|candidate| !taken(candidate))
        .unwrap_or_default()
}

/// The auth a `security` requirement list asks for, as a Velvet auth with
/// `{{token}}` (or `{{username}}`/`{{password}}`, or `{{api_key}}`)
/// placeholders to fill in an environment. `None` when there is no
/// requirement Velvet can send (no `security`, or only schemes it can't send,
/// such as cookie API keys).
/// An explicitly empty list means no auth at all.
fn spec_auth(root: &Value, security: &Value) -> Option<AuthConfig> {
    let requirements = security.as_array()?;
    if requirements.is_empty()
        || requirements
            .iter()
            .any(|r| r.as_object().is_some_and(|o| o.is_empty()))
    {
        return Some(AuthConfig {
            auth_type: AuthType::None,
            ..AuthConfig::default()
        });
    }
    let schemes = root["components"]["securitySchemes"]
        .as_object()
        .or_else(|| root["securityDefinitions"].as_object())?;
    requirements
        .iter()
        .filter_map(|r| r.as_object())
        .flat_map(|r| r.keys())
        .find_map(|scheme_name| {
            let scheme = schemes.get(scheme_name)?;
            let kind = scheme["type"].as_str().unwrap_or("");
            let http_scheme = scheme["scheme"].as_str().unwrap_or("").to_lowercase();
            if (kind == "http" && http_scheme == "bearer")
                || kind == "oauth2"
                || kind == "openIdConnect"
            {
                Some(AuthConfig {
                    auth_type: AuthType::Bearer,
                    bearer_token: "{{token}}".to_string(),
                    ..AuthConfig::default()
                })
            } else if kind == "apiKey" {
                let api_key_in = match scheme["in"].as_str() {
                    Some("header") => ApiKeyLocation::Header,
                    Some("query") => ApiKeyLocation::Query,
                    // Cookie keys aren't supported.
                    _ => return None,
                };
                Some(AuthConfig {
                    auth_type: AuthType::ApiKey,
                    api_key_name: scheme["name"].as_str()?.to_string(),
                    api_key_value: "{{api_key}}".to_string(),
                    api_key_in,
                    ..AuthConfig::default()
                })
            } else if (kind == "http" && http_scheme == "basic") || kind == "basic" {
                Some(AuthConfig {
                    auth_type: AuthType::Basic,
                    basic_username: "{{username}}".to_string(),
                    basic_password: "{{password}}".to_string(),
                    ..AuthConfig::default()
                })
            } else {
                None
            }
        })
}

/// The auth most operations ask for, for specs that only declare `security`
/// per operation. Open operations (no auth) don't count.
fn most_common_operation_auth(root: &Value) -> Option<AuthConfig> {
    let mut counts: Vec<(AuthConfig, usize)> = Vec::new();
    for methods in root["paths"].as_object()?.values() {
        for (method, op) in methods.as_object().into_iter().flatten() {
            if method == "parameters" || op.get("security").is_none() {
                continue;
            }
            let Some(auth) =
                spec_auth(root, &op["security"]).filter(|a| a.auth_type != AuthType::None)
            else {
                continue;
            };
            match counts.iter_mut().find(|(a, _)| *a == auth) {
                Some((_, n)) => *n += 1,
                None => counts.push((auth, 1)),
            }
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|(auth, _)| auth)
}

/// The API's base URL for the collection's `{{baseUrl}}` variable: OpenAPI
/// 3 `servers[0].url` (made absolute against the spec's own URL when it is
/// relative) or Swagger 2 `schemes[0]://host + basePath`.
fn openapi_base_url(v: &Value, source_url: Option<&str>) -> Option<String> {
    let base = if let Some(server) = v["servers"][0]["url"].as_str() {
        let mut url = server.to_string();
        // Fill `{var}` server templates with their declared defaults.
        if let Some(vars) = v["servers"][0]["variables"].as_object() {
            for (name, var) in vars {
                if let Some(default) = var["default"].as_str() {
                    url = url.replace(&format!("{{{}}}", name), default);
                }
            }
        }
        if url.contains("://") {
            url
        } else {
            let source = source_url?;
            let scheme_end = source.find("://")? + 3;
            let origin_end = source[scheme_end..]
                .find('/')
                .map(|i| scheme_end + i)
                .unwrap_or(source.len());
            format!("{}/{}", &source[..origin_end], url.trim_start_matches('/'))
        }
    } else {
        let host = v["host"].as_str()?;
        let scheme = v["schemes"][0].as_str().unwrap_or("https");
        format!(
            "{}://{}{}",
            scheme,
            host,
            v["basePath"].as_str().unwrap_or("")
        )
    };
    Some(base.trim_end_matches('/').to_string())
}

/// Parses an OpenAPI/Swagger document, which may be JSON (optionally with
/// minor mistakes `repair_json` can fix) or YAML — YAML is in fact the more
/// common way OpenAPI 3 specs are authored in the wild.
fn parse_openapi_document(content: &str) -> Result<Value, String> {
    match serde_json::from_str(content) {
        Ok(v) => Ok(v),
        Err(json_err) => {
            let repaired = repair_json(content);
            if let Ok(v) = serde_json::from_str(&repaired) {
                return Ok(v);
            }
            serde_norway::from_str(content)
                .map_err(|_| format!("Failed to parse JSON: {}", json_err))
        }
    }
}

fn swagger_content_type<'a>(op_details: &'a Value, root: &'a Value) -> &'a str {
    let consumes = op_details["consumes"]
        .as_array()
        .or_else(|| root["consumes"].as_array());
    if let Some(arr) = consumes {
        if let Some(ct) = arr.iter().find_map(|c| c.as_str()) {
            return ct;
        }
    }
    "application/json"
}

fn extract_body_from_media_type(ct: &str, media_type: &Value, root: &Value) -> RequestBody {
    let mut body = RequestBody::default();

    match ct {
        "application/json" | "text/plain" => {
            body.body_type = BodyType::Raw;
            if let Some(example) = media_type["example"].as_str() {
                body.raw_content = example.to_string();
            } else if media_type["example"].is_object() || media_type["example"].is_array() {
                body.raw_content =
                    serde_json::to_string_pretty(&media_type["example"]).unwrap_or_default();
            } else if let Some(examples) = media_type["examples"].as_object() {
                if let Some((_, first)) = examples.iter().next() {
                    if let Some(val) = first["value"].as_str() {
                        body.raw_content = val.to_string();
                    } else if !first["value"].is_null() {
                        body.raw_content =
                            serde_json::to_string_pretty(&first["value"]).unwrap_or_default();
                    }
                }
            } else {
                body.raw_content =
                    extract_raw_body_from_schema(&media_type["schema"], root).unwrap_or_default();
            }
        }
        "application/x-www-form-urlencoded" => {
            body.body_type = BodyType::UrlEncoded;
            let schema = &media_type["schema"];
            let resolved_schema = if let Some(ref_path) = schema["$ref"].as_str() {
                resolve_ref(ref_path, root).unwrap_or(schema)
            } else {
                schema
            };
            if let Some(properties) = resolved_schema["properties"].as_object() {
                for (name, prop_schema) in properties {
                    let example = prop_schema["example"]
                        .as_str()
                        .or_else(|| prop_schema["default"].as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| {
                            let sample = generate_sample_from_schema(prop_schema, root);
                            if sample.is_string() {
                                sample.as_str().unwrap().to_string()
                            } else if !sample.is_null() {
                                sample.to_string()
                            } else {
                                "string".to_string()
                            }
                        });
                    body.url_encoded_fields.push((name.clone(), example).into());
                }
            }
        }
        "multipart/form-data" => {
            body.body_type = BodyType::Multipart;
            let schema = &media_type["schema"];
            let resolved_schema = if let Some(ref_path) = schema["$ref"].as_str() {
                resolve_ref(ref_path, root).unwrap_or(schema)
            } else {
                schema
            };
            if let Some(properties) = resolved_schema["properties"].as_object() {
                for (name, prop_schema) in properties {
                    let is_file = prop_schema["format"].as_str() == Some("binary")
                        || prop_schema["format"].as_str() == Some("base64");
                    let example = prop_schema["example"]
                        .as_str()
                        .or_else(|| prop_schema["default"].as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| {
                            let sample = generate_sample_from_schema(prop_schema, root);
                            if sample.is_string() {
                                sample.as_str().unwrap().to_string()
                            } else if !sample.is_null() {
                                sample.to_string()
                            } else {
                                "string".to_string()
                            }
                        });
                    body.multipart_fields.push(MultipartField {
                        key: name.clone(),
                        value: example,
                        is_file,
                        enabled: true,
                        description: String::new(),
                    });
                }
            }
        }
        _ => {}
    }

    body
}

fn extract_raw_body_from_schema(schema: &Value, root: &Value) -> Option<String> {
    if schema.is_null() {
        return None;
    }
    if let Some(example) = schema.get("example").or_else(|| schema.get("default")) {
        return Some(serde_json::to_string_pretty(example).unwrap_or_default());
    }
    let sample = generate_sample_from_schema(schema, root);
    if sample.is_null() {
        None
    } else {
        Some(serde_json::to_string_pretty(&sample).unwrap_or_default())
    }
}

fn generate_sample_from_schema(schema: &Value, root: &Value) -> Value {
    if let Some(example) = schema.get("example").or_else(|| schema.get("default")) {
        return example.clone();
    }

    // Resolve $ref — supports both OpenAPI 3.0 (#/components/schemas/) and Swagger 2.0 (#/definitions/)
    if let Some(ref_path) = schema["$ref"].as_str() {
        if let Some(resolved) = resolve_ref(ref_path, root) {
            return generate_sample_from_schema(resolved, root);
        }
        return Value::Null;
    }

    // oneOf / anyOf — pick first non-null variant
    let one_of = schema["oneOf"]
        .as_array()
        .or_else(|| schema["anyOf"].as_array());
    if let Some(variants) = one_of {
        for variant in variants {
            if variant["type"].as_str() == Some("null") {
                continue;
            }
            if let Some(arr) = variant["type"].as_array() {
                if arr.len() == 1 && arr[0].as_str() == Some("null") {
                    continue;
                }
            }
            let sample = generate_sample_from_schema(variant, root);
            if !sample.is_null() {
                return sample;
            }
        }
        return Value::Null;
    }

    // allOf — merge all schemas
    if let Some(schemas) = schema["allOf"].as_array() {
        let mut obj = serde_json::Map::new();
        for sub in schemas {
            if let Value::Object(sub_obj) = generate_sample_from_schema(sub, root) {
                for (k, v) in sub_obj {
                    obj.insert(k, v);
                }
            }
        }
        return if obj.is_empty() {
            Value::Null
        } else {
            Value::Object(obj)
        };
    }

    // Resolve type — OAS 3.1 allows arrays like ["string", "null"]
    let type_str: String = match schema.get("type") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(arr)) => arr
            .iter()
            .find_map(|v| v.as_str().filter(|&s| s != "null"))
            .unwrap_or("null")
            .to_string(),
        _ => "object".to_string(),
    };

    match type_str.as_str() {
        "null" => Value::Null,
        "object" => {
            let mut obj = serde_json::Map::new();
            if let Some(properties) = schema["properties"].as_object() {
                for (prop_name, prop_schema) in properties {
                    obj.insert(
                        prop_name.clone(),
                        generate_sample_from_schema(prop_schema, root),
                    );
                }
            }
            Value::Object(obj)
        }
        "array" => {
            let items = &schema["items"];
            if !items.is_null() {
                Value::Array(vec![generate_sample_from_schema(items, root)])
            } else {
                Value::Array(vec![])
            }
        }
        "string" => {
            if let Some(enum_vals) = schema["enum"].as_array() {
                enum_vals
                    .first()
                    .cloned()
                    .unwrap_or(Value::String("string".to_string()))
            } else {
                match schema["format"].as_str() {
                    Some("date-time") => Value::String("2024-03-15T12:00:00Z".to_string()),
                    Some("date") => Value::String("2024-03-15".to_string()),
                    Some("email") => Value::String("user@example.com".to_string()),
                    Some("uuid") => {
                        Value::String("123e4567-e89b-12d3-a456-426614174000".to_string())
                    }
                    _ => Value::String("string".to_string()),
                }
            }
        }
        "number" => Value::Number(serde_json::Number::from_f64(0.0).unwrap()),
        "integer" => Value::Number(serde_json::Number::from(0)),
        "boolean" => Value::Bool(true),
        _ => Value::Null,
    }
}

fn resolve_ref<'a>(ref_path: &str, root: &'a Value) -> Option<&'a Value> {
    if let Some(name) = ref_path.strip_prefix("#/components/schemas/") {
        let v = &root["components"]["schemas"][name];
        if !v.is_null() {
            return Some(v);
        }
    }
    if let Some(name) = ref_path.strip_prefix("#/definitions/") {
        let v = &root["definitions"][name];
        if !v.is_null() {
            return Some(v);
        }
    }
    None
}

/// Best-effort JSON repair: fixes unquoted non-JSON tokens (e.g. `12583SS`, `foo`)
/// by quoting them as strings. Safe to run on already-valid JSON.
fn repair_json(input: &str) -> String {
    let mut result = String::with_capacity(input.len() + 64);
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        let c = chars[i];

        if c == '"' {
            // Copy JSON string verbatim, respecting escape sequences
            result.push('"');
            i += 1;
            while i < len {
                let sc = chars[i];
                result.push(sc);
                i += 1;
                if sc == '\\' && i < len {
                    result.push(chars[i]);
                    i += 1;
                } else if sc == '"' {
                    break;
                }
            }
        } else if c.is_ascii_alphanumeric() || c == '-' {
            // Potential unquoted token outside a string — read it fully
            let start = i;
            while i < len {
                let tc = chars[i];
                if tc.is_ascii_alphanumeric() || tc == '.' {
                    i += 1;
                } else if tc == '-' || tc == '+' {
                    if i == start {
                        // Leading sign for a negative/positive number
                        i += 1;
                    } else {
                        // Allow only after 'e'/'E' (exponential notation like 1e-5)
                        let prev = chars[i - 1];
                        if prev == 'e' || prev == 'E' {
                            i += 1;
                        } else {
                            break;
                        }
                    }
                } else {
                    break;
                }
            }
            let token: String = chars[start..i].iter().collect();
            let is_valid = matches!(token.as_str(), "true" | "false" | "null")
                || token.parse::<i64>().is_ok()
                || token.parse::<f64>().is_ok();

            if is_valid {
                result.push_str(&token);
            } else {
                result.push('"');
                for tc in token.chars() {
                    if tc == '\\' || tc == '"' {
                        result.push('\\');
                    }
                    result.push(tc);
                }
                result.push('"');
            }
        } else {
            result.push(c);
            i += 1;
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BodyType, CollectionItem};

    #[test]
    fn test_parse_multipart_openapi() {
        let content = r#"{
          "openapi": "3.0.0",
          "info": {
            "title": "Multipart Test",
            "version": "1.0.0"
          },
          "paths": {
            "/upload": {
              "post": {
                "summary": "Upload a file",
                "requestBody": {
                  "content": {
                    "multipart/form-data": {
                      "schema": {
                        "type": "object",
                        "properties": {
                          "file": {
                            "type": "string",
                            "format": "binary"
                          },
                          "description": {
                            "type": "string",
                            "default": "A test file"
                          }
                        }
                      }
                    }
                  }
                },
                "responses": {
                  "200": { "description": "OK" }
                }
              }
            }
          }
        }"#;

        let result = parse_openapi(content, None).unwrap();
        if let CollectionItem::Folder { items, .. } = result {
            assert_eq!(items.len(), 1);
            // Check for "upload" folder
            if let CollectionItem::Folder { name, items, .. } = &items[0] {
                assert_eq!(name, "upload");
                assert_eq!(items.len(), 1);
                if let CollectionItem::Request(_, request) = &items[0] {
                    assert_eq!(request.body.body_type, BodyType::Multipart);
                    assert_eq!(request.body.multipart_fields.len(), 2);

                    let file_field = request
                        .body
                        .multipart_fields
                        .iter()
                        .find(|f| f.key == "file")
                        .unwrap();
                    assert!(file_field.is_file);

                    let desc_field = request
                        .body
                        .multipart_fields
                        .iter()
                        .find(|f| f.key == "description")
                        .unwrap();
                    assert!(!desc_field.is_file);
                    assert_eq!(desc_field.value, "A test file");
                } else {
                    panic!("Expected Request item");
                }
            } else {
                panic!("Expected Folder 'upload'");
            }
        } else {
            panic!("Expected Folder");
        }
    }

    #[test]
    fn test_parse_urlencoded_openapi() {
        let content = r#"{
          "openapi": "3.0.0",
          "info": {
            "title": "Urlencoded Test",
            "version": "1.0.0"
          },
          "paths": {
            "/login": {
              "post": {
                "summary": "Login",
                "requestBody": {
                  "content": {
                    "application/x-www-form-urlencoded": {
                      "schema": {
                        "type": "object",
                        "properties": {
                          "username": {
                            "type": "string",
                            "default": "user1"
                          },
                          "password": {
                            "type": "string",
                            "default": "pass"
                          }
                        }
                      }
                    }
                  }
                },
                "responses": {
                  "200": { "description": "OK" }
                }
              }
            }
          }
        }"#;

        let result = parse_openapi(content, None).unwrap();
        if let CollectionItem::Folder { items, .. } = result {
            assert_eq!(items.len(), 1);
            // Check for "login" folder
            if let CollectionItem::Folder { name, items, .. } = &items[0] {
                assert_eq!(name, "login");
                assert_eq!(items.len(), 1);
                if let CollectionItem::Request(_, request) = &items[0] {
                    assert_eq!(request.body.body_type, BodyType::UrlEncoded);
                    assert_eq!(request.body.url_encoded_fields.len(), 2);

                    let username_field = request
                        .body
                        .url_encoded_fields
                        .iter()
                        .find(|r| r.key == "username")
                        .unwrap();
                    assert_eq!(username_field.value, "user1");

                    let password_field = request
                        .body
                        .url_encoded_fields
                        .iter()
                        .find(|r| r.key == "password")
                        .unwrap();
                    assert_eq!(password_field.value, "pass");
                } else {
                    panic!("Expected Request item");
                }
            } else {
                panic!("Expected Folder 'login'");
            }
        } else {
            panic!("Expected Folder");
        }
    }

    #[test]
    fn test_parse_nested_paths() {
        let content = r#"{
          "openapi": "3.0.0",
          "info": { "title": "Nested API", "version": "1.0.0" },
          "paths": {
            "/api/v1/users": {
              "get": { "summary": "List Users", "responses": { "200": { "description": "OK" } } }
            }
          }
        }"#;
        let result = parse_openapi(content, None).unwrap();

        if let CollectionItem::Folder { name, items, .. } = result {
            assert_eq!(name, "Nested API");
            assert_eq!(items.len(), 1);

            // Check for "api" folder
            if let CollectionItem::Folder { name, items, .. } = &items[0] {
                assert_eq!(name, "api");
                assert_eq!(items.len(), 1);

                // Check for "v1" folder
                if let CollectionItem::Folder { name, items, .. } = &items[0] {
                    assert_eq!(name, "v1");
                    assert_eq!(items.len(), 1);

                    // Check for "users" folder
                    if let CollectionItem::Folder { name, items, .. } = &items[0] {
                        assert_eq!(name, "users");
                        assert_eq!(items.len(), 1);

                        // Check for "List Users" request
                        if let CollectionItem::Request(name, _) = &items[0] {
                            assert_eq!(name, "List Users");
                        } else {
                            panic!("Expected Request 'List Users', got {:?}", items[0]);
                        }
                    } else {
                        panic!("Expected Folder 'users', got {:?}", items[0]);
                    }
                } else {
                    panic!("Expected Folder 'v1', got {:?}", items[0]);
                }
            } else {
                panic!("Expected Folder 'api', got {:?}", items[0]);
            }
        } else {
            panic!("Expected root Folder 'Nested API'");
        }
    }

    #[test]
    fn test_parse_openapi_3_yaml() {
        // OpenAPI 3 specs are commonly authored as YAML rather than JSON.
        let content = r#"
openapi: "3.0.0"
info:
  title: YAML API
  version: "1.0.0"
paths:
  /widgets:
    get:
      summary: List widgets
      parameters:
        - name: page
          in: query
          example: "1"
      responses:
        "200":
          description: OK
    post:
      summary: Create widget
      requestBody:
        content:
          application/json:
            schema:
              type: object
              properties:
                name:
                  type: string
                  example: "Foo"
      responses:
        "201":
          description: Created
"#;

        let result = parse_openapi(content, None).unwrap();
        if let CollectionItem::Folder { name, items, .. } = result {
            assert_eq!(name, "YAML API");
            assert_eq!(items.len(), 1);
            if let CollectionItem::Folder { name, items, .. } = &items[0] {
                assert_eq!(name, "widgets");
                assert_eq!(items.len(), 2);
                assert!(items.iter().any(|i| matches!(i, CollectionItem::Request(n, r) if n == "List widgets" && r.params.iter().any(|r| r.key == "page" && r.value == "1"))));
                assert!(items.iter().any(|i| matches!(i, CollectionItem::Request(n, r) if n == "Create widget" && r.body.body_type == BodyType::Raw && r.body.raw_content.contains("Foo"))));
            } else {
                panic!("Expected Folder 'widgets'");
            }
        } else {
            panic!("Expected root Folder 'YAML API'");
        }
    }

    #[test]
    fn openapi_base_url_from_servers_with_defaults_and_relative_paths() {
        let v: Value = serde_json::from_str(r#"{"servers":[{"url":"https://{env}.example.com/v1/","variables":{"env":{"default":"api"}}}]}"#).unwrap();
        assert_eq!(
            openapi_base_url(&v, None).as_deref(),
            Some("https://api.example.com/v1")
        );

        let v: Value = serde_json::from_str(r#"{"servers":[{"url":"/api/v3"}]}"#).unwrap();
        assert_eq!(
            openapi_base_url(&v, Some("https://petstore3.swagger.io/api/v3/openapi.json"))
                .as_deref(),
            Some("https://petstore3.swagger.io/api/v3")
        );
        assert_eq!(openapi_base_url(&v, None), None);
    }

    #[test]
    fn swagger2_base_url_from_host() {
        let v: Value = serde_json::from_str(r#"{"swagger":"2.0","host":"petstore.swagger.io","basePath":"/v2","schemes":["https"]}"#).unwrap();
        assert_eq!(
            openapi_base_url(&v, None).as_deref(),
            Some("https://petstore.swagger.io/v2")
        );
    }

    fn folder<'a>(items: &'a [CollectionItem], wanted: &str) -> &'a [CollectionItem] {
        items
            .iter()
            .find_map(|i| match i {
                CollectionItem::Folder { name, items, .. } if name == wanted => {
                    Some(items.as_slice())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no folder {}", wanted))
    }

    fn request<'a>(items: &'a [CollectionItem], wanted: &str) -> &'a RequestState {
        items
            .iter()
            .find_map(|i| match i {
                CollectionItem::Request(name, r) if name == wanted => Some(r),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no request {}", wanted))
    }

    #[test]
    fn tags_names_and_per_operation_bearer_auth() {
        let content = r#"{
          "openapi": "3.1.0",
          "info": { "title": "School", "version": "1" },
          "components": { "securitySchemes": { "bearer_auth": { "type": "http", "scheme": "bearer" } } },
          "paths": {
            "/api/announcements": {
              "get": {
                "tags": ["Announcements"], "operationId": "get_announcements_api",
                "security": [{ "bearer_auth": [] }],
                "parameters": [
                  { "name": "limit", "in": "query", "required": false, "schema": { "type": "integer" } },
                  { "name": "class_id", "in": "query", "required": true, "schema": { "type": "string" } }
                ]
              }
            },
            "/api/announcements/{id}": {
              "get": { "tags": ["Announcements"], "operationId": "getAnnouncement", "security": [{ "bearer_auth": [] }] }
            },
            "/api/login": { "post": { "tags": ["Authentication"], "summary": "Log in" } },
            "/health": { "get": {} }
          }
        }"#;
        let CollectionItem::Folder { items, auth, .. } = parse_openapi(content, None).unwrap()
        else {
            panic!()
        };
        assert_eq!(auth.auth_type, AuthType::Bearer);
        assert_eq!(auth.bearer_token, "{{token}}");

        let announcements = folder(&items, "Announcements");
        let list = request(announcements, "Get announcements api");
        assert_eq!(list.auth.auth_type, AuthType::Inherit);
        // The optional, valueless `limit` is left out; the required one stays.
        assert_eq!(list.params, vec![("class_id".to_string(), String::new())]);
        assert_eq!(
            request(announcements, "Get announcement").auth.auth_type,
            AuthType::Inherit
        );

        // An operation without security, in a spec that only sets it per
        // operation, is open.
        assert_eq!(
            request(folder(&items, "Authentication"), "Log in")
                .auth
                .auth_type,
            AuthType::None
        );
        // Untagged operations still follow their path.
        assert_eq!(
            request(folder(&items, "health"), "GET /health")
                .auth
                .auth_type,
            AuthType::None
        );
    }

    #[test]
    fn api_key_security_schemes_import_as_api_key_auth() {
        let spec = |location: &str| {
            format!(
                r#"{{
                  "openapi": "3.0.0",
                  "info": {{ "title": "T", "version": "1" }},
                  "security": [{{ "key": [] }}],
                  "components": {{ "securitySchemes": {{ "key": {{ "type": "apiKey", "name": "X-API-Key", "in": "{location}" }} }} }},
                  "paths": {{ "/a": {{ "get": {{ "summary": "A" }} }} }}
                }}"#
            )
        };
        let auth_of = |location: &str| match parse_openapi(&spec(location), None).unwrap() {
            CollectionItem::Folder { auth, .. } => auth,
            _ => panic!(),
        };
        let header = auth_of("header");
        assert_eq!(header.auth_type, AuthType::ApiKey);
        assert_eq!(header.api_key_name, "X-API-Key");
        assert_eq!(header.api_key_value, "{{api_key}}");
        assert_eq!(header.api_key_in, ApiKeyLocation::Header);
        assert_eq!(auth_of("query").api_key_in, ApiKeyLocation::Query);
        assert_ne!(auth_of("cookie").auth_type, AuthType::ApiKey);
    }

    #[test]
    fn document_security_with_an_open_operation() {
        let content = r#"{
          "openapi": "3.0.0",
          "info": { "title": "T", "version": "1" },
          "security": [{ "basic": [] }],
          "components": { "securitySchemes": { "basic": { "type": "http", "scheme": "basic" } } },
          "paths": {
            "/a": { "get": { "summary": "A" } },
            "/b": { "get": { "summary": "B", "security": [] } }
          }
        }"#;
        let CollectionItem::Folder { items, auth, .. } = parse_openapi(content, None).unwrap()
        else {
            panic!()
        };
        assert_eq!(auth.auth_type, AuthType::Basic);
        assert_eq!(
            request(folder(&items, "a"), "A").auth.auth_type,
            AuthType::Inherit
        );
        assert_eq!(
            request(folder(&items, "b"), "B").auth.auth_type,
            AuthType::None
        );
    }

    #[test]
    fn humanizes_operation_ids_and_dedupes_names() {
        assert_eq!(humanize_identifier("get_user_by_id"), "Get user by id");
        assert_eq!(humanize_identifier("listPetsV2"), "List pets v2");
        assert_eq!(humanize_identifier("create-order"), "Create order");
        let existing = vec![CollectionItem::Request(
            "List".into(),
            RequestState::new(HttpMethod::GET),
        )];
        assert_eq!(unique_request_name(&existing, "List"), "List (2)");
    }
}
