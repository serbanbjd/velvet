use anyhow::{Result, Context};
use openapiv3::{OpenAPI, ReferenceOr};
use serde_yaml;
use serde_json;
use crate::engine::models::{CollectionItem, HttpMethod, RequestState};

pub fn parse_openapi(content: &str, is_yaml: bool) -> Result<Vec<CollectionItem>> {
    let openapi: OpenAPI = if is_yaml {
        serde_yaml::from_str(content).context("Failed to parse OpenAPI YAML")?
    } else {
        serde_json::from_str(content).context("Failed to parse OpenAPI JSON")?
    };

    let base_url = openapi.servers.first().map(|s| s.url.clone()).unwrap_or_else(String::new);
    let title = openapi.info.title.clone();

    let mut items = Vec::new();

    for (path, item) in openapi.paths.paths.iter() {
        let reference_item = match item {
            ReferenceOr::Item(i) => i,
            ReferenceOr::Reference { .. } => continue, // Ignore references for now
        };

        if let Some(op) = reference_item.get.as_ref() {
            items.push(create_request(&base_url, path, HttpMethod::GET, op));
        }
        if let Some(op) = reference_item.post.as_ref() {
            items.push(create_request(&base_url, path, HttpMethod::POST, op));
        }
        if let Some(op) = reference_item.put.as_ref() {
            items.push(create_request(&base_url, path, HttpMethod::PUT, op));
        }
        if let Some(op) = reference_item.delete.as_ref() {
            items.push(create_request(&base_url, path, HttpMethod::DELETE, op));
        }
        if let Some(op) = reference_item.patch.as_ref() {
            items.push(create_request(&base_url, path, HttpMethod::PATCH, op));
        }
    }

    Ok(vec![CollectionItem::Folder(title, items)])
}

fn create_request(base_url: &str, path: &str, method: HttpMethod, op: &openapiv3::Operation) -> CollectionItem {
    let mut req = RequestState::new(method);
    req.url = format!("{}{}", base_url, path);
    let name = op.summary.clone().unwrap_or_else(|| format!("{:?} {}", req.method, path));
    CollectionItem::Request(name, req)
}
