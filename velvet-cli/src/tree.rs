//! Addressing collection items by name path, e.g. `"Stripe/Customers/List"`:
//! the first segment is the collection, the last one the item itself.

use crate::engine::collections;
use crate::engine::models::{
    AuthConfig, AuthType, CollectionItem, EnvVariable, KeyValue, RequestState,
};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

pub fn segments(path: &str) -> Vec<String> {
    path.split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

/// Splits a request path into its folder segments and request name.
pub fn split_request_path(path: &str) -> Result<(Vec<String>, String)> {
    let mut parts = segments(path);
    let name = parts.pop().ok_or_else(|| anyhow!("empty request path"))?;
    if parts.is_empty() {
        bail!(
            "'{}' needs a collection: use <Collection>/[Folder/...]/<Request>",
            path
        );
    }
    Ok((parts, name))
}

/// Index path of the folder at `folders`, creating any that are missing.
/// Returns whether anything was created.
pub fn ensure_folder(
    items: &mut Vec<CollectionItem>,
    folders: &[String],
) -> Result<(Vec<usize>, bool)> {
    let mut index_path: Vec<usize> = Vec::new();
    let mut created = false;
    for segment in folders {
        let children = collections::folder_items(items, &index_path)
            .ok_or_else(|| anyhow!("'{}' is not a folder", segment))?;
        let existing = children
            .iter()
            .position(|c| matches!(c, CollectionItem::Folder { name, .. } if name == segment));
        index_path = match existing {
            Some(i) => {
                index_path.push(i);
                index_path
            }
            None => {
                created = true;
                let folder = CollectionItem::Folder {
                    name: segment.clone(),
                    items: Vec::new(),
                    source_url: None,
                    variables: Vec::new(),
                    auth: Default::default(),
                    path: None,
                    scripts: Default::default(),
                    headers: Vec::new(),
                    description: String::new(),
                };
                collections::append_to_folder(items, &index_path, folder)
                    .ok_or_else(|| anyhow!("could not create folder '{}'", segment))?
            }
        };
    }
    Ok((index_path, created))
}

/// Variables of the collection (top-level folder) called `name`.
pub fn collection_variables_mut<'a>(
    items: &'a mut [CollectionItem],
    name: &str,
) -> Result<&'a mut Vec<EnvVariable>> {
    items
        .iter_mut()
        .find_map(|item| match item {
            CollectionItem::Folder {
                name: n, variables, ..
            } if n == name => Some(variables),
            _ => None,
        })
        .ok_or_else(|| anyhow!("no collection named '{}'", name))
}

/// Default auth of the collection (top-level folder) called `name`.
pub fn collection_auth_mut<'a>(
    items: &'a mut [CollectionItem],
    name: &str,
) -> Result<&'a mut AuthConfig> {
    items
        .iter_mut()
        .find_map(|item| match item {
            CollectionItem::Folder { name: n, auth, .. } if n == name => Some(auth),
            _ => None,
        })
        .ok_or_else(|| anyhow!("no collection named '{}'", name))
}

/// Where the collection `name` is kept as a folder of files, if it is.
pub fn collection_path_mut<'a>(
    items: &'a mut [CollectionItem],
    name: &str,
) -> Result<&'a mut Option<String>> {
    items
        .iter_mut()
        .find_map(|item| match item {
            CollectionItem::Folder { name: n, path, .. } if n == name => Some(path),
            _ => None,
        })
        .ok_or_else(|| anyhow!("no collection named '{}'", name))
}

/// Index path of the folder a request saved at `path` would be in, when
/// that folder exists.
fn folder_of(items: &[CollectionItem], path: &str) -> Option<Vec<usize>> {
    let (folders, _) = split_request_path(path).ok()?;
    collections::find_folder_by_name_path(items, &folders.join("/"))
}

/// The auth a request saved at `path` is sent with: its own, or its
/// folders' when it inherits (like the app's `variables::request_auth`).
pub fn effective_auth(
    items: &[CollectionItem],
    path: Option<&str>,
    own: &AuthConfig,
) -> AuthConfig {
    if own.auth_type != AuthType::Inherit {
        return own.clone();
    }
    let at = path.and_then(|p| folder_of(items, p));
    crate::engine::variables::inherited_auth_in(items, at.as_deref())
}

/// Variables of the collection and folders the request at `path` lives
/// in, outermost first; empty when there is no such collection.
pub fn collection_variables_for(
    items: &[CollectionItem],
    globals: &[EnvVariable],
    path: &str,
) -> Vec<EnvVariable> {
    let at = folder_of(items, path);
    crate::engine::variables::base_variables(items, globals, at.as_deref())
}

/// The headers the folders above a request at `path` add to it.
pub fn inherited_headers_for(items: &[CollectionItem], path: &str) -> Vec<KeyValue> {
    let at = folder_of(items, path);
    crate::engine::variables::inherited_headers_in(items, at.as_deref())
}

/// Index path of the request at `path`, if it exists.
pub fn find_request(items: &[CollectionItem], path: &str) -> Result<Option<Vec<usize>>> {
    let (folders, name) = split_request_path(path)?;
    let Some(folder_path) = collections::find_folder_by_name_path(items, &folders.join("/")) else {
        return Ok(None);
    };
    let children = collections::folder_items(items, &folder_path).unwrap_or(&[]);
    Ok(children
        .iter()
        .position(|c| matches!(c, CollectionItem::Request(n, _) if *n == name))
        .map(|i| {
            let mut p = folder_path.clone();
            p.push(i);
            p
        }))
}

pub fn get_request<'a>(items: &'a [CollectionItem], path: &str) -> Result<&'a RequestState> {
    let index_path =
        find_request(items, path)?.ok_or_else(|| anyhow!("no saved request at '{}'", path))?;
    match collections::item_at(items, &index_path) {
        Some(CollectionItem::Request(_, request)) => Ok(request),
        _ => bail!("no saved request at '{}'", path),
    }
}

pub fn get_request_mut<'a>(
    items: &'a mut [CollectionItem],
    path: &str,
) -> Result<&'a mut RequestState> {
    let mut current = items;
    let (folders, name) = split_request_path(path)?;
    for segment in &folders {
        current = current
            .iter_mut()
            .find_map(|c| match c {
                CollectionItem::Folder { name, items, .. } if name == segment => {
                    Some(items.as_mut_slice())
                }
                _ => None,
            })
            .ok_or_else(|| anyhow!("no folder '{}' in '{}'", segment, path))?;
    }
    current
        .iter_mut()
        .find_map(|c| match c {
            CollectionItem::Request(n, r) if *n == name => Some(r),
            _ => None,
        })
        .ok_or_else(|| anyhow!("no saved request at '{}'", path))
}

/// Index path of the folder or request at `path`; a request wins when a
/// folder and a request share the name.
pub fn find_item(items: &[CollectionItem], path: &str) -> Result<Vec<usize>> {
    if segments(path).len() > 1 {
        if let Some(p) = find_request(items, path)? {
            return Ok(p);
        }
    }
    collections::find_folder_by_name_path(items, path)
        .ok_or_else(|| anyhow!("nothing at '{}'", path))
}

pub fn to_json(items: &[CollectionItem]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|item| match item {
                CollectionItem::Folder { name, items, .. } => json!({
                    "type": "folder",
                    "name": name,
                    "items": to_json(items),
                }),
                CollectionItem::Request(name, request) => json!({
                    "type": "request",
                    "name": name,
                    "method": request.method,
                    "url": request.url,
                }),
            })
            .collect(),
    )
}

pub fn print(items: &[CollectionItem], depth: usize) {
    let indent = "  ".repeat(depth);
    for item in items {
        match item {
            CollectionItem::Folder { name, items, .. } => {
                say!("{}{}/", indent, name);
                print(items, depth + 1);
            }
            CollectionItem::Request(name, request) => {
                say!(
                    "{}{:<6} {}  {}",
                    indent,
                    format!("{:?}", request.method),
                    name,
                    request.url
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::models::HttpMethod;

    #[test]
    fn ensure_folder_creates_missing_parents_once() {
        let mut items = Vec::new();
        let path = segments("Api / Users");
        let (first, created) = ensure_folder(&mut items, &path).unwrap();
        assert!(created);
        let (second, created_again) = ensure_folder(&mut items, &path).unwrap();
        assert!(!created_again);
        assert_eq!(first, second);
        assert_eq!(items.len(), 1);
    }

    #[test]
    fn finds_requests_by_name_path() {
        let mut items = Vec::new();
        let (folder, _) = ensure_folder(&mut items, &segments("Api/Users")).unwrap();
        let request = CollectionItem::Request("List".into(), RequestState::new(HttpMethod::GET));
        collections::append_to_folder(&mut items, &folder, request).unwrap();
        assert!(get_request(&items, "Api/Users/List").is_ok());
        assert!(get_request(&items, "Api/List").is_err());
        assert!(split_request_path("List").is_err());
        get_request_mut(&mut items, "Api/Users/List").unwrap().url = "https://x".into();
        assert_eq!(
            get_request(&items, "Api/Users/List").unwrap().url,
            "https://x"
        );
    }
}
