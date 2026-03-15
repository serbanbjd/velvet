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

                let mut request = RequestState::new(method);
                
                // Construct URL
                let servers = v["servers"].as_array();
                let base_url = servers.and_then(|s: &Vec<Value>| s.get(0))
                    .and_then(|s| s["url"].as_str())
                    .unwrap_or("http://localhost");
                
                request.url = format!("{}{}", base_url, path);

                items.push(CollectionItem::Request(summary.to_string(), request));
            }
        }
    }

    Ok(CollectionItem::Folder { name: title, items, source_url })
}
