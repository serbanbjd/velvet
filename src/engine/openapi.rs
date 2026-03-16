use serde_json::Value;
use crate::engine::models::{CollectionItem, RequestState, HttpMethod};

pub fn parse_openapi(content: &str, source_url: Option<String>) -> Result<CollectionItem, String> {
    let v: Value = if let Ok(v) = serde_json::from_str(content) {
        v
    } else {
        serde_json::from_str(content).map_err(|e| format!("Failed to parse JSON: {}", e))?
    };

    let title = v["info"]["title"].as_str().unwrap_or("Imported Collection").to_string();
    let mut items = Vec::new();

    if let Some(paths) = v["paths"].as_object() {
        for (path, methods) in paths {
            let methods_obj = match methods.as_object() {
                Some(obj) => obj,
                None => continue,
            };
            for (method_name, op_details) in methods_obj {
                let method_name_str: &str = method_name;
                let method_name_lower = method_name_str.to_lowercase();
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
                
                // Construct URL
                // Use {{baseUrl}} for the host as requested by the issue
                let base_url = "{{baseUrl}}";
                request.url = format!("{}{}", base_url, path);

                // Prepopulate Parameters (Query and Header)
                let mut all_params = Vec::new();
                // Parameters from path level
                if let Some(path_params) = methods["parameters"].as_array() {
                    all_params.extend(path_params.iter());
                }
                // Parameters from operation level
                if let Some(op_params) = op_details["parameters"].as_array() {
                    all_params.extend(op_params.iter());
                }

                for param in all_params {
                    let name = param["name"].as_str().unwrap_or("").to_string();
                    if name.is_empty() { continue; }
                    
                    let r#in = param["in"].as_str().unwrap_or("query");
                    let example = param["example"].as_str()
                        .or_else(|| param["schema"]["default"].as_str())
                        .or_else(|| param["schema"]["example"].as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| "".to_string());

                    match r#in {
                        "query" => request.params.push((name, example)),
                        "header" => request.headers.push((name, example)),
                        _ => {} // path, cookie - not currently handled in RequestState
                    }
                }

                // Prepopulate Body
                if let Some(request_body) = op_details["requestBody"].as_object() {
                    if let Some(content) = request_body["content"].as_object() {
                        // Priority order for content types
                        let content_types = ["application/json", "application/x-www-form-urlencoded", "text/plain"];
                        for ct in content_types {
                            if let Some(media_type) = content.get(ct) {
                                // 1. Check for example
                                if let Some(example) = media_type["example"].as_str() {
                                    request.body = Some(example.to_string());
                                } else if media_type["example"].is_object() || media_type["example"].is_array() {
                                    request.body = Some(serde_json::to_string_pretty(&media_type["example"]).unwrap_or_default());
                                }
                                // 2. Check for examples (plural)
                                else if let Some(examples) = media_type["examples"].as_object() {
                                    if let Some((_, first_example)) = examples.iter().next() {
                                        if let Some(value) = first_example["value"].as_str() {
                                            request.body = Some(value.to_string());
                                        } else if !first_example["value"].is_null() {
                                            request.body = Some(serde_json::to_string_pretty(&first_example["value"]).unwrap_or_default());
                                        }
                                    }
                                }
                                // 3. Check for schema default/example
                                else if let Some(schema) = media_type["schema"].as_object() {
                                    if let Some(example) = schema.get("example").or_else(|| schema.get("default")) {
                                        request.body = Some(serde_json::to_string_pretty(example).unwrap_or_default());
                                    } else {
                                        // 4. Generate from schema
                                        let sample = generate_sample_from_schema(&media_type["schema"], &v);
                                        if !sample.is_null() {
                                            request.body = Some(serde_json::to_string_pretty(&sample).unwrap_or_default());
                                        }
                                    }
                                }
                                
                                // Add Content-Type header if body is present
                                if request.body.is_some() {
                                    request.headers.push(("Content-Type".to_string(), ct.to_string()));
                                }
                                break;
                            }
                        }
                    }
                }

                items.push(CollectionItem::Request(summary.to_string(), request));
            }
        }
    }

    Ok(CollectionItem::Folder { name: title, items, source_url })
}

fn generate_sample_from_schema(schema: &Value, root: &Value) -> Value {
    if let Some(example) = schema.get("example").or_else(|| schema.get("default")) {
        return example.clone();
    }

    // Resolve $ref
    if let Some(ref_path) = schema["$ref"].as_str() {
        if ref_path.starts_with("#/components/schemas/") {
            let schema_name = &ref_path["#/components/schemas/".len()..];
            if let Some(ref_schema) = root["components"]["schemas"][schema_name].as_object() {
                return generate_sample_from_schema(&Value::Object(ref_schema.clone()), root);
            }
        }
        return Value::Null;
    }

    // Handle oneOf / anyOf — pick the first non-null variant
    let one_of = schema["oneOf"].as_array().or_else(|| schema["anyOf"].as_array());
    if let Some(variants) = one_of {
        for variant in variants {
            // Skip explicit null-type entries
            if variant["type"].as_str() == Some("null") {
                continue;
            }
            // Skip {"type": ["null"]} entries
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

    // Handle allOf — merge all schemas (simplified: fold properties together)
    if let Some(schemas) = schema["allOf"].as_array() {
        let mut obj = serde_json::Map::new();
        for sub in schemas {
            if let Value::Object(sub_obj) = generate_sample_from_schema(sub, root) {
                for (k, v) in sub_obj {
                    obj.insert(k, v);
                }
            }
        }
        if !obj.is_empty() {
            return Value::Object(obj);
        }
        return Value::Null;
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
