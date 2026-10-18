//! Which `{{variables}}` a request can see, and where each one is defined.
//!
//! A request saved in a collection sees that collection's variables plus the
//! active environment's; the environment wins when both define a name
//! (Postman's precedence), so environments can still switch e.g. prod and
//! staging. Drafts only see the active environment.

use crate::engine::models::{AppData, CollectionItem, EnvVariable, Environment};

/// Where a variable is defined: an environment or a collection, by index
/// into `AppData::environments` / `AppData::collections`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarSource {
    Environment(usize),
    Collection(usize),
}

/// The variable list of an environment or collection.
pub fn variables_of(app: &AppData, source: VarSource) -> Option<&Vec<EnvVariable>> {
    match source {
        VarSource::Environment(i) => app.environments.get(i).map(|e| &e.variables),
        VarSource::Collection(i) => match app.collections.get(i) {
            Some(CollectionItem::Folder { variables, .. }) => Some(variables),
            _ => None,
        },
    }
}

pub fn variables_of_mut(app: &mut AppData, source: VarSource) -> Option<&mut Vec<EnvVariable>> {
    match source {
        VarSource::Environment(i) => app.environments.get_mut(i).map(|e| &mut e.variables),
        VarSource::Collection(i) => match app.collections.get_mut(i) {
            Some(CollectionItem::Folder { variables, .. }) => Some(variables),
            _ => None,
        },
    }
}

/// A variable as a request sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct VarInfo {
    pub value: String,
    pub secret: bool,
    pub source: VarSource,
    pub source_name: String,
}

/// Index of the collection (top-level folder) a saved request lives in,
/// from its tab's `(folder path, name)` reference.
pub fn collection_index_for(app: &AppData, collection_ref: Option<&(String, String)>) -> Option<usize> {
    let (folder_path, _) = collection_ref?;
    let root_name = folder_path.split('/').next().filter(|s| !s.is_empty())?;
    app.collections
        .iter()
        .position(|item| matches!(item, CollectionItem::Folder { name, .. } if name == root_name))
}

pub fn collection_variables(app: &AppData, collection_index: usize) -> &[EnvVariable] {
    match app.collections.get(collection_index) {
        Some(CollectionItem::Folder { variables, .. }) => variables,
        _ => &[],
    }
}

/// The single variable set used to resolve a request: collection variables
/// first, active environment after, so `Environment::value_of` (last
/// enabled wins) gives the environment precedence.
pub fn request_scope(app: &AppData, collection_ref: Option<&(String, String)>) -> Option<Environment> {
    let active = app.environments.iter().find(|e| e.is_active);
    let collection_vars = collection_index_for(app, collection_ref)
        .map(|i| collection_variables(app, i))
        .unwrap_or_default();
    if active.is_none() && collection_vars.is_empty() {
        return None;
    }
    let mut scope = Environment::new(active.map(|e| e.name.clone()).unwrap_or_default());
    scope.is_active = true;
    scope.variables.extend(collection_vars.iter().cloned());
    if let Some(env) = active {
        scope.variables.extend(env.variables.iter().cloned());
    }
    Some(scope)
}

/// Looks up `name` the way sending would: active environment first, then
/// the request's collection. Only enabled variables count.
pub fn lookup(app: &AppData, collection_ref: Option<&(String, String)>, name: &str) -> Option<VarInfo> {
    let find = |vars: &[EnvVariable]| vars.iter().rev().find(|v| v.enabled && v.key == name).cloned();

    if let Some((index, env)) = app.environments.iter().enumerate().find(|(_, e)| e.is_active) {
        if let Some(var) = find(&env.variables) {
            return Some(VarInfo {
                value: var.effective_value().to_string(),
                secret: var.secret,
                source: VarSource::Environment(index),
                source_name: env.name.clone(),
            });
        }
    }
    let index = collection_index_for(app, collection_ref)?;
    let var = find(collection_variables(app, index))?;
    let source_name = match &app.collections[index] {
        CollectionItem::Folder { name, .. } => name.clone(),
        CollectionItem::Request(name, _) => name.clone(),
    };
    Some(VarInfo {
        value: var.effective_value().to_string(),
        secret: var.secret,
        source: VarSource::Collection(index),
        source_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> AppData {
        let mut app = AppData::default();
        app.collections = vec![
            CollectionItem::Folder {
                name: "Users".to_string(),
                items: vec![],
                source_url: None,
                variables: vec![EnvVariable::new("baseUrl", "https://users.example.com"), EnvVariable::new("token", "c")],
            },
            CollectionItem::Folder {
                name: "Orders".to_string(),
                items: vec![],
                source_url: None,
                variables: vec![EnvVariable::new("baseUrl", "https://orders.example.com")],
            },
        ];
        let mut env = Environment::new("Prod");
        env.is_active = true;
        env.variables = vec![EnvVariable::new("token", "from-env")];
        app.environments = vec![env];
        app
    }

    fn cref(folder: &str) -> (String, String) {
        (folder.to_string(), "Req".to_string())
    }

    #[test]
    fn each_collection_resolves_its_own_base_url() {
        let app = app();
        let users = request_scope(&app, Some(&cref("Users/Admin"))).unwrap();
        let orders = request_scope(&app, Some(&cref("Orders"))).unwrap();
        assert_eq!(users.value_of("baseUrl"), Some("https://users.example.com"));
        assert_eq!(orders.value_of("baseUrl"), Some("https://orders.example.com"));
    }

    #[test]
    fn environment_overrides_collection() {
        let app = app();
        let scope = request_scope(&app, Some(&cref("Users"))).unwrap();
        assert_eq!(scope.value_of("token"), Some("from-env"));
        let info = lookup(&app, Some(&cref("Users")), "token").unwrap();
        assert_eq!(info.source, VarSource::Environment(0));
        let info = lookup(&app, Some(&cref("Users")), "baseUrl").unwrap();
        assert_eq!(info.source, VarSource::Collection(0));
        assert_eq!(info.source_name, "Users");
    }

    #[test]
    fn drafts_only_see_the_environment() {
        let app = app();
        assert!(lookup(&app, None, "baseUrl").is_none());
        assert_eq!(request_scope(&app, None).unwrap().value_of("token"), Some("from-env"));
    }
}
