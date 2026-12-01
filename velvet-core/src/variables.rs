//! Which `{{variables}}` a request can see, and where each one is defined.
//!
//! A request saved in a collection sees the workspace's globals, its
//! collection's and folders' variables and the active environment's; the
//! environment wins over a folder, a folder over the globals (Postman's
//! precedence), so environments can still switch e.g. prod and staging.
//! Drafts see the globals and the active environment. A collection kept as
//! a folder can also have a `.env` file, used as `{{process.env.NAME}}`.

use crate::collections::{item_at, item_at_mut};
use crate::models::{
    AppData, AuthConfig, AuthType, CollectionItem, EnvVariable, Environment, KeyValue,
};

/// Where a variable is defined: an environment, by index into
/// `AppData::environments`, a collection or folder, by its index path
/// into `AppData::collections` (a collection is one index long), the
/// workspace's globals, or a collection folder's `.env` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VarSource {
    Environment(usize),
    Collection(Vec<usize>),
    /// The workspace's global variables.
    Globals,
    /// The `.env` file of the collection at this index (read only).
    DotEnv(usize),
}

/// The variable list of an environment, collection or folder.
pub fn variables_of<'a>(app: &'a AppData, source: &VarSource) -> Option<&'a Vec<EnvVariable>> {
    match source {
        VarSource::Environment(i) => app.environments.get(*i).map(|e| &e.variables),
        VarSource::Collection(path) => match item_at(&app.collections, path) {
            Some(CollectionItem::Folder { variables, .. }) => Some(variables),
            _ => None,
        },
        VarSource::Globals => Some(&app.globals),
        VarSource::DotEnv(_) => None,
    }
}

pub fn variables_of_mut<'a>(
    app: &'a mut AppData,
    source: &VarSource,
) -> Option<&'a mut Vec<EnvVariable>> {
    match source {
        VarSource::Environment(i) => app.environments.get_mut(*i).map(|e| &mut e.variables),
        VarSource::Collection(path) => match item_at_mut(&mut app.collections, path) {
            Some(CollectionItem::Folder { variables, .. }) => Some(variables),
            _ => None,
        },
        VarSource::Globals => Some(&mut app.globals),
        VarSource::DotEnv(_) => None,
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

/// Index path of the folder holding the saved request with id `saved_id`:
/// its collection, then each folder down to the request. `None` for
/// drafts.
pub fn folder_path_for(app: &AppData, saved_id: Option<&str>) -> Option<Vec<usize>> {
    let mut path = crate::collections::find_request(&app.collections, saved_id?)?;
    path.pop();
    Some(path)
}

/// The folders a request at `at` is in, outermost (its collection) first.
fn folders<'a>(
    collections: &'a [CollectionItem],
    at: Option<&'a [usize]>,
) -> impl DoubleEndedIterator<Item = (&'a [usize], &'a CollectionItem)> + 'a {
    let at = at.unwrap_or_default();
    (1..=at.len()).filter_map(move |depth| {
        let path = &at[..depth];
        item_at(collections, path)
            .filter(|item| matches!(item, CollectionItem::Folder { .. }))
            .map(|item| (path, item))
    })
}

pub fn collection_variables(app: &AppData, collection_index: usize) -> &[EnvVariable] {
    match app.collections.get(collection_index) {
        Some(CollectionItem::Folder { variables, .. }) => variables,
        _ => &[],
    }
}

// The functions below take `at`, the index path of the folder a request is
// saved in (see `folder_path_for`), or `None` for drafts.

/// The authorization a request is sent with: its own, or, when set to
/// [`AuthType::Inherit`], that of the nearest folder above it that sets one
/// (a collection's `None` means no auth). A draft inherits no auth.
pub fn request_auth(app: &AppData, at: Option<&[usize]>, auth: &AuthConfig) -> AuthConfig {
    if auth.auth_type != AuthType::Inherit {
        return auth.clone();
    }
    inherited_auth(app, at)
}

/// The authorization a request at `at` set to inherit is sent with.
pub fn inherited_auth(app: &AppData, at: Option<&[usize]>) -> AuthConfig {
    inherited_auth_in(&app.collections, at)
}

/// [`inherited_auth`] for the collections alone.
pub fn inherited_auth_in(collections: &[CollectionItem], at: Option<&[usize]>) -> AuthConfig {
    for (path, folder) in folders(collections, at).rev() {
        let CollectionItem::Folder { auth, .. } = folder else {
            continue;
        };
        let passes = auth.auth_type == AuthType::Inherit
            || (path.len() > 1 && auth.auth_type == AuthType::None);
        if !passes {
            return auth.clone();
        }
    }
    AuthConfig::default()
}

/// The folder whose auth a request at `at` set to inherit gets, by index
/// path, and its name. `None` when no folder sets one.
pub fn inherited_auth_source(app: &AppData, at: Option<&[usize]>) -> Option<(Vec<usize>, String)> {
    for (path, folder) in folders(&app.collections, at).rev() {
        let CollectionItem::Folder { auth, name, .. } = folder else {
            continue;
        };
        if auth.auth_type == AuthType::Inherit || auth.auth_type == AuthType::None {
            continue;
        }
        return Some((path.to_vec(), name.clone()));
    }
    None
}

/// The headers the folders above a request at `at` add to it, in order;
/// a nearer folder's header replaces an outer one's of the same name.
pub fn inherited_headers(app: &AppData, at: Option<&[usize]>) -> Vec<KeyValue> {
    inherited_headers_in(&app.collections, at)
}

/// [`inherited_headers`] for the collections alone.
pub fn inherited_headers_in(collections: &[CollectionItem], at: Option<&[usize]>) -> Vec<KeyValue> {
    let mut out: Vec<KeyValue> = Vec::new();
    for (_, folder) in folders(collections, at) {
        let CollectionItem::Folder { headers, .. } = folder else {
            continue;
        };
        for header in headers
            .iter()
            .filter(|h| h.enabled && !h.key.trim().is_empty())
        {
            out.retain(|h| !h.key.trim().eq_ignore_ascii_case(header.key.trim()));
            out.push(header.clone());
        }
    }
    out
}

/// `own` headers with the `inherited` ones in front, except those the
/// request sets itself (by name, rows that are on).
pub fn with_inherited_headers(inherited: Vec<KeyValue>, own: Vec<KeyValue>) -> Vec<KeyValue> {
    let mut out: Vec<KeyValue> = inherited
        .into_iter()
        .filter(|h| {
            !own.iter()
                .any(|o| o.enabled && o.key.trim().eq_ignore_ascii_case(h.key.trim()))
        })
        .collect();
    out.extend(own);
    out
}

/// The single variable set used to resolve a request: its folders'
/// variables from the collection down, then the active environment's, so
/// `Environment::value_of` (last enabled wins) gives the nearer folder and
/// then the environment precedence.
pub fn request_scope(app: &AppData, at: Option<&[usize]>) -> Option<Environment> {
    let active = app.environments.iter().find(|e| e.is_active);
    let folder_vars = base_variables(&app.collections, &app.globals, at);
    if active.is_none() && folder_vars.is_empty() {
        return None;
    }
    let mut scope = Environment::new(active.map(|e| e.name.clone()).unwrap_or_default());
    scope.is_active = true;
    scope.variables = folder_vars;
    if let Some(env) = active {
        scope.variables.extend(env.variables.iter().cloned());
    }
    Some(scope)
}

/// What a request at `at` sees before the environment, lowest precedence
/// first: its collection folder's `.env` values (as `process.env.NAME`),
/// the workspace's globals, then its folders' variables from the
/// collection down.
pub fn base_variables(
    collections: &[CollectionItem],
    globals: &[EnvVariable],
    at: Option<&[usize]>,
) -> Vec<EnvVariable> {
    let mut vars = dotenv_of(collections, at);
    vars.extend(globals.iter().cloned());
    vars.extend(folder_variables_in(collections, at));
    vars
}

/// The `.env` values of the collection a request at `at` is in, when it's
/// kept as a folder of files.
pub(crate) fn dotenv_of(collections: &[CollectionItem], at: Option<&[usize]>) -> Vec<EnvVariable> {
    match at
        .and_then(|at| at.first())
        .and_then(|i| collections.get(*i))
    {
        Some(CollectionItem::Folder {
            path: Some(dir), ..
        }) => crate::dotenv::variables(std::path::Path::new(dir)),
        _ => Vec::new(),
    }
}

/// The variables of the folders at `at`, from the collection down, so a
/// lookup taking the last match gives the nearest folder's.
pub fn folder_variables_in(
    collections: &[CollectionItem],
    at: Option<&[usize]>,
) -> Vec<EnvVariable> {
    let mut vars = Vec::new();
    for (_, folder) in folders(collections, at) {
        if let CollectionItem::Folder { variables, .. } = folder {
            vars.extend(variables.iter().cloned());
        }
    }
    vars
}

/// Looks up `name` the way sending would: active environment first, then
/// the request's folders from the nearest up to its collection, then the
/// globals, then the collection folder's `.env`. Only enabled variables
/// count.
pub fn lookup(app: &AppData, at: Option<&[usize]>, name: &str) -> Option<VarInfo> {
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
    for (path, folder) in folders(&app.collections, at).rev() {
        let CollectionItem::Folder {
            variables,
            name: folder_name,
            ..
        } = folder
        else {
            continue;
        };
        if let Some(var) = find(variables) {
            return Some(VarInfo {
                value: var.effective_value().to_string(),
                secret: var.secret,
                source: VarSource::Collection(path.to_vec()),
                source_name: folder_name.clone(),
            });
        }
    }
    if let Some(var) = find(&app.globals) {
        return Some(VarInfo {
            value: var.effective_value().to_string(),
            secret: var.secret,
            source: VarSource::Globals,
            source_name: "Globals".to_string(),
        });
    }
    if name.starts_with(crate::dotenv::PREFIX) {
        if let Some(var) = find(&dotenv_of(&app.collections, at)) {
            let root = at.and_then(|at| at.first()).copied().unwrap_or_default();
            return Some(VarInfo {
                value: var.effective_value().to_string(),
                secret: var.secret,
                source: VarSource::DotEnv(root),
                source_name: crate::dotenv::FILE_NAME.to_string(),
            });
        }
    }
    None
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
                headers: Vec::new(),
                description: String::new(),
            },
            CollectionItem::Folder {
                name: "Orders".to_string(),
                items: vec![],
                source_url: None,
                variables: vec![EnvVariable::new("baseUrl", "https://orders.example.com")],
                auth: AuthConfig::default(),
                path: None,
                scripts: Default::default(),
                headers: Vec::new(),
                description: String::new(),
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

    const USERS: Option<&[usize]> = Some(&[0]);
    const ORDERS: Option<&[usize]> = Some(&[1]);

    #[test]
    fn collection_index_comes_from_the_request_id() {
        let mut app = app();
        let mut request = crate::models::RequestState::new(crate::models::HttpMethod::GET);
        request.id = "r1".to_string();
        if let CollectionItem::Folder { items, .. } = &mut app.collections[1] {
            items.push(CollectionItem::Request("Req".into(), request));
        }
        assert_eq!(collection_index_for(&app, Some("r1")), Some(1));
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
        assert_eq!(info.source, VarSource::Collection(vec![0]));
        assert_eq!(info.source_name, "Users");
    }

    /// Users > Admin > Audit, with a request in Audit.
    fn nested() -> AppData {
        let mut app = app();
        let folder = |name: &str, items, variables, auth, headers| CollectionItem::Folder {
            name: name.to_string(),
            items,
            source_url: None,
            variables,
            auth,
            path: None,
            scripts: Default::default(),
            headers,
            description: String::new(),
        };
        let audit = folder(
            "Audit",
            vec![],
            vec![EnvVariable::new("level", "deep")],
            AuthConfig::default(),
            vec![KeyValue::new("X-Team", "audit")],
        );
        let admin = folder(
            "Admin",
            vec![audit],
            vec![
                EnvVariable::new("baseUrl", "https://admin.example.com"),
                EnvVariable::new("level", "admin"),
            ],
            AuthConfig {
                auth_type: AuthType::ApiKey,
                api_key_name: "X-Key".into(),
                api_key_value: "k".into(),
                ..AuthConfig::default()
            },
            vec![
                KeyValue::new("X-Team", "admin"),
                KeyValue::new("Accept", "application/json"),
                KeyValue {
                    enabled: false,
                    ..KeyValue::new("X-Debug", "1")
                },
            ],
        );
        if let CollectionItem::Folder { items, .. } = &mut app.collections[0] {
            items.push(admin);
        }
        app
    }

    #[test]
    fn folders_add_auth_variables_and_headers() {
        let app = nested();
        let audit: Option<&[usize]> = Some(&[0, 0, 0]);
        // The nearest folder that sets auth wins; Audit's None passes through.
        let auth = request_auth(&app, audit, &AuthConfig::inherit());
        assert_eq!(auth.auth_type, AuthType::ApiKey);
        assert_eq!(
            inherited_auth_source(&app, audit),
            Some((vec![0, 0], "Admin".to_string()))
        );
        // A request's own auth still wins.
        let own = AuthConfig::default();
        assert_eq!(request_auth(&app, audit, &own).auth_type, AuthType::None);

        let scope = request_scope(&app, audit).unwrap();
        assert_eq!(scope.value_of("level"), Some("deep"));
        assert_eq!(scope.value_of("baseUrl"), Some("https://admin.example.com"));
        assert_eq!(scope.value_of("token"), Some("from-env"));
        let info = lookup(&app, audit, "level").unwrap();
        assert_eq!(info.source, VarSource::Collection(vec![0, 0, 0]));
        assert_eq!(info.source_name, "Audit");
        let info = lookup(&app, audit, "baseUrl").unwrap();
        assert_eq!(info.source, VarSource::Collection(vec![0, 0]));

        let headers = inherited_headers(&app, audit);
        assert_eq!(
            headers,
            vec![("Accept", "application/json"), ("X-Team", "audit")]
        );
        let own = vec![KeyValue::new("accept", "text/plain")];
        assert_eq!(
            with_inherited_headers(headers, own),
            vec![("X-Team", "audit"), ("accept", "text/plain")]
        );

        // Requests right in the collection don't see the folders.
        assert_eq!(
            request_auth(&app, USERS, &AuthConfig::inherit()).auth_type,
            AuthType::Bearer
        );
        assert!(inherited_headers(&app, USERS).is_empty());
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
