use serde_json::Value;
use crate::engine::models::{CollectionItem, RequestState, HttpMethod};

pub fn parse_openapi(content: &str, source_url: Option<String>) -> Result<CollectionItem, String> {
    let v: Value = serde_json::from_str(content)
        .or_else(|_| {
            let repaired = repair_json(content);
            serde_json::from_str(&repaired)
        })
        .map_err(|e| format!("Failed to parse JSON: {}", e))?;

    let title = v["info"]["title"].as_str().unwrap_or("Imported Collection").to_string();
    let mut items = Vec::new();

    if let Some(paths) = v["paths"].as_object() {
        for (path, methods) in paths {
            let methods_obj = match methods.as_object() {
                Some(obj) => obj,
                None => continue,
            };
            for (method_name, op_details) in methods_obj {
                let method_name_lower = method_name.to_lowercase();
                let method = match method_name_lower.as_str() {
                    "get" => HttpMethod::GET,
                    "post" => HttpMethod::POST,
                    "put" => HttpMethod::PUT,
                    "delete" => HttpMethod::DELETE,
                    "patch" => HttpMethod::PATCH,
                    _ => continue,
                };

                let summary = op_details["summary"].as_str()
                    .or_else(|| op_details["operationId"].as_str())
                    .unwrap_or(path);

                let mut request = RequestState::new(method.clone());
                request.name = summary.to_string();
                request.url = format!("{{{{baseUrl}}}}{}", path);

                // Collect all parameters (path-level then operation-level)
                let mut all_params: Vec<&Value> = Vec::new();
                if let Some(path_params) = methods["parameters"].as_array() {
                    all_params.extend(path_params.iter());
                }
                if let Some(op_params) = op_details["parameters"].as_array() {
                    all_params.extend(op_params.iter());
                }

                let mut form_data: Vec<(String, String)> = Vec::new();
                let mut body_schema: Option<&Value> = None;

                for param in &all_params {
                    let name = param["name"].as_str().unwrap_or("").to_string();
                    if name.is_empty() { continue; }

                    let location = param["in"].as_str().unwrap_or("query");
                    let example = param["example"].as_str()
                        .or_else(|| param["schema"]["default"].as_str())
                        .or_else(|| param["schema"]["example"].as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_default();

                    match location {
                        "query" => request.params.push((name, example)),
                        "header" => request.headers.push((name, example)),
                        "formData" => form_data.push((name, example)),
                        "body" => body_schema = Some(&param["schema"]),
                        _ => {}
                    }
                }

                // Build body — OpenAPI 3.0 requestBody takes priority, then Swagger 2.0 body param
                if let Some(request_body) = op_details["requestBody"].as_object() {
                    if let Some(content_obj) = request_body["content"].as_object() {
                        let content_types = ["application/json", "application/x-www-form-urlencoded", "text/plain"];
                        for ct in content_types {
                            if let Some(media_type) = content_obj.get(ct) {
                                request.body = extract_body_from_media_type(media_type, &v);
                                if request.body.is_some() {
                                    request.headers.push(("Content-Type".to_string(), ct.to_string()));
                                    break;
                                }
                            }
                        }
                    }
                } else if let Some(schema) = body_schema {
                    // Swagger 2.0 body parameter
                    let ct = swagger_content_type(op_details, &v);
                    request.body = extract_body_from_schema(schema, &v);
                    if request.body.is_some() {
                        request.headers.push(("Content-Type".to_string(), ct.to_string()));
                    }
                } else if !form_data.is_empty() {
                    // formData parameters → URL-encoded body
                    let body = form_data.iter()
                        .map(|(k, v)| format!("{}={}", k, v))
                        .collect::<Vec<_>>()
                        .join("&");
                    request.body = Some(body);
                    request.headers.push(("Content-Type".to_string(), "application/x-www-form-urlencoded".to_string()));
                }

                items.push(CollectionItem::Request(summary.to_string(), request));
            }
        }
    }

    Ok(CollectionItem::Folder { name: title, items, source_url })
}

fn swagger_content_type<'a>(op_details: &'a Value, root: &'a Value) -> &'a str {
    let consumes = op_details["consumes"].as_array()
        .or_else(|| root["consumes"].as_array());
    if let Some(arr) = consumes {
        if let Some(ct) = arr.iter().find_map(|c| c.as_str()) {
            return ct;
        }
    }
    "application/json"
}

fn extract_body_from_media_type(media_type: &Value, root: &Value) -> Option<String> {
    if let Some(example) = media_type["example"].as_str() {
        return Some(example.to_string());
    }
    if media_type["example"].is_object() || media_type["example"].is_array() {
        return Some(serde_json::to_string_pretty(&media_type["example"]).unwrap_or_default());
    }
    if let Some(examples) = media_type["examples"].as_object() {
        if let Some((_, first)) = examples.iter().next() {
            if let Some(val) = first["value"].as_str() {
                return Some(val.to_string());
            } else if !first["value"].is_null() {
                return Some(serde_json::to_string_pretty(&first["value"]).unwrap_or_default());
            }
        }
    }
    extract_body_from_schema(&media_type["schema"], root)
}

fn extract_body_from_schema(schema: &Value, root: &Value) -> Option<String> {
    if schema.is_null() { return None; }
    if let Some(example) = schema.get("example").or_else(|| schema.get("default")) {
        return Some(serde_json::to_string_pretty(example).unwrap_or_default());
    }
    let sample = generate_sample_from_schema(schema, root);
    if sample.is_null() { None } else { Some(serde_json::to_string_pretty(&sample).unwrap_or_default()) }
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
    let one_of = schema["oneOf"].as_array().or_else(|| schema["anyOf"].as_array());
    if let Some(variants) = one_of {
        for variant in variants {
            if variant["type"].as_str() == Some("null") { continue; }
            if let Some(arr) = variant["type"].as_array() {
                if arr.len() == 1 && arr[0].as_str() == Some("null") { continue; }
            }
            let sample = generate_sample_from_schema(variant, root);
            if !sample.is_null() { return sample; }
        }
        return Value::Null;
    }

    // allOf — merge all schemas
    if let Some(schemas) = schema["allOf"].as_array() {
        let mut obj = serde_json::Map::new();
        for sub in schemas {
            if let Value::Object(sub_obj) = generate_sample_from_schema(sub, root) {
                for (k, v) in sub_obj { obj.insert(k, v); }
            }
        }
        return if obj.is_empty() { Value::Null } else { Value::Object(obj) };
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
                    obj.insert(prop_name.clone(), generate_sample_from_schema(prop_schema, root));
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
                enum_vals.first().cloned().unwrap_or(Value::String("string".to_string()))
            } else {
                match schema["format"].as_str() {
                    Some("date-time") => Value::String("2024-03-15T12:00:00Z".to_string()),
                    Some("date") => Value::String("2024-03-15".to_string()),
                    Some("email") => Value::String("user@example.com".to_string()),
                    Some("uuid") => Value::String("123e4567-e89b-12d3-a456-426614174000".to_string()),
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
        if !v.is_null() { return Some(v); }
    }
    if let Some(name) = ref_path.strip_prefix("#/definitions/") {
        let v = &root["definitions"][name];
        if !v.is_null() { return Some(v); }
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
                        if prev == 'e' || prev == 'E' { i += 1; } else { break; }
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
                    if tc == '\\' || tc == '"' { result.push('\\'); }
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
