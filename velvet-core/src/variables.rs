//! Which `{{variables}}` a request can see, and where each one is defined.
//!
//! A request saved in a collection sees that collection's variables plus the
//! active environment's; the environment wins when both define a name
//! (Postman's precedence), so environments can still switch e.g. prod and
//! staging. Drafts only see the active environment.

use crate::models::{AppData, AuthConfig, AuthType, CollectionItem, EnvVariable, Environment};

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

/// Index of the collection (top-level folder) holding the saved request
/// with id `saved_id`. `None` for drafts.
pub fn collection_index_for(app: &AppData, saved_id: Option<&str>) -> Option<usize> {
    crate::collections::find_request(&app.collections, saved_id?)?
        .first()
        .copied()
}

pub fn collection_variables(app: &AppData, collection_index: usize) -> &[EnvVariable] {
    match app.collections.get(collection_index) {
        Some(CollectionItem::Folder { variables, .. }) => variables,
        _ => &[],
    }
}

/// Default authorization of the collection at `collection_index`.
pub fn collection_auth(app: &AppData, collection_index: usize) -> Option<&AuthConfig> {
    match app.collections.get(collection_index) {
        Some(CollectionItem::Folder { auth, .. }) => Some(auth),
        _ => None,
    }
}

// The functions below take `collection`, the index of the collection a
// request is saved in (see `collection_index_for`), or `None` for drafts.

/// The authorization a request is sent with: its own, or its collection's
/// when set to [`AuthType::Inherit`]. A request outside a collection, or in
/// one without auth, inherits no auth.
pub fn request_auth(app: &AppData, collection: Option<usize>, auth: &AuthConfig) -> AuthConfig {
    if auth.auth_type != AuthType::Inherit {
        return auth.clone();
    }
    collection
        .and_then(|i| collection_auth(app, i))
        .filter(|a| a.auth_type != AuthType::Inherit)
        .cloned()
        .unwrap_or_default()
}

/// The single variable set used to resolve a request: collection variables
/// first, active environment after, so `Environment::value_of` (last
/// enabled wins) gives the environment precedence.
pub fn request_scope(app: &AppData, collection: Option<usize>) -> Option<Environment> {
    let active = app.environments.iter().find(|e| e.is_active);
    let collection_vars = collection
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
pub fn lookup(app: &AppData, collection: Option<usize>, name: &str) -> Option<VarInfo> {
    let find = |vars: &[EnvVariable]| {
        vars.iter()
            .rev()
            .find(|v| v.enabled && v.key == name)
            .cloned()
    };

    if let Some((index, env)) = app
        .environments
        .iter()
        .enumerate()
        .find(|(_, e)| e.is_active)
    {
        if let Some(var) = find(&env.variables) {
            return Some(VarInfo {
                value: var.effective_value().to_string(),
                secret: var.secret,
                source: VarSource::Environment(index),
                source_name: env.name.clone(),
            });
        }
    }
    let index = collection?;
    let var = find(collection_variables(app, index))?;
    let source_name = match app.collections.get(index)? {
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
        let collections = vec![
            CollectionItem::Folder {
                name: "Users".to_string(),
                items: vec![],
                source_url: None,
                variables: vec![
                    EnvVariable::new("baseUrl", "https://users.example.com"),
                    EnvVariable::new("token", "c"),
                ],
                auth: AuthConfig {
                    auth_type: AuthType::Bearer,
                    bearer_token: "{{token}}".to_string(),
                    ..AuthConfig::default()
                },
                path: None,
                scripts: Default::default(),
            },
            CollectionItem::Folder {
                name: "Orders".to_string(),
                items: vec![],
                source_url: None,
                variables: vec![EnvVariable::new("baseUrl", "https://orders.example.com")],
                auth: AuthConfig::default(),
                path: None,
                scripts: Default::default(),
            },
        ];
        let mut env = Environment::new("Prod");
        env.is_active = true;
        env.variables = vec![EnvVariable::new("token", "from-env")];
        AppData {
            collections,
            environments: vec![env],
            ..AppData::default()
        }
    }

    const USERS: Option<usize> = Some(0);
    const ORDERS: Option<usize> = Some(1);

    #[test]
    fn collection_index_comes_from_the_request_id() {
        let mut app = app();
        let mut request = crate::models::RequestState::new(crate::models::HttpMethod::GET);
        request.id = "r1".to_string();
        if let CollectionItem::Folder { items, .. } = &mut app.collections[1] {
            items.push(CollectionItem::Request("Req".into(), request));
        }
        assert_eq!(collection_index_for(&app, Some("r1")), ORDERS);
        assert_eq!(collection_index_for(&app, Some("nope")), None);
        assert_eq!(collection_index_for(&app, None), None);
    }

    #[test]
    fn each_collection_resolves_its_own_base_url() {
        let app = app();
        let users = request_scope(&app, USERS).unwrap();
        let orders = request_scope(&app, ORDERS).unwrap();
        assert_eq!(users.value_of("baseUrl"), Some("https://users.example.com"));
        assert_eq!(
            orders.value_of("baseUrl"),
            Some("https://orders.example.com")
        );
    }

    #[test]
    fn environment_overrides_collection() {
        let app = app();
        let scope = request_scope(&app, USERS).unwrap();
        assert_eq!(scope.value_of("token"), Some("from-env"));
        let info = lookup(&app, USERS, "token").unwrap();
        assert_eq!(info.source, VarSource::Environment(0));
        let info = lookup(&app, USERS, "baseUrl").unwrap();
        assert_eq!(info.source, VarSource::Collection(0));
        assert_eq!(info.source_name, "Users");
    }

    #[test]
    fn drafts_only_see_the_environment() {
        let app = app();
        assert!(lookup(&app, None, "baseUrl").is_none());
        assert_eq!(
            request_scope(&app, None).unwrap().value_of("token"),
            Some("from-env")
        );
    }

    #[test]
    fn inherit_uses_the_collection_auth() {
        let app = app();
        let auth = request_auth(&app, USERS, &AuthConfig::inherit());
        assert_eq!(auth.auth_type, AuthType::Bearer);
        assert_eq!(auth.bearer_token, "{{token}}");
    }

    #[test]
    fn inherit_without_collection_auth_sends_none() {
        let app = app();
        assert_eq!(
            request_auth(&app, ORDERS, &AuthConfig::inherit()).auth_type,
            AuthType::None
        );
        assert_eq!(
            request_auth(&app, None, &AuthConfig::inherit()).auth_type,
            AuthType::None
        );
    }

    #[test]
    fn own_auth_overrides_the_collection() {
        let app = app();
        let own = AuthConfig {
            auth_type: AuthType::Basic,
            basic_username: "u".to_string(),
            ..AuthConfig::default()
        };
        assert_eq!(request_auth(&app, USERS, &own), own);
        let none = AuthConfig::default();
        assert_eq!(request_auth(&app, USERS, &none).auth_type, AuthType::None);
    }
}
