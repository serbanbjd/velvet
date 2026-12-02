//! Running one request end to end, the same way in the app, velvet-cli
//! and the collection runner: look up the auth it inherits, run the
//! pre-request scripts, send it with its collection's and the active
//! environment's variables, apply its captures, run the post-response
//! scripts, and add it to the history.
//!
//! The data is reached through [`DataAccess`] in short reads and writes,
//! never held while the request is in flight, so the app stays editable
//! (and a request that moves while it runs is found again by its id).

use crate::capture::apply_captures;
use crate::models::{
    record_history, AppData, CaptureResult, EnvVariable, Environment, RequestState, ResponseData,
    ScriptReport,
};
use crate::network::Clients;
use crate::networking::{send_request, SendError};
use crate::scripting::{apply_changes, run_scripts_async, scripts_for, Phase, ScriptVars};
use crate::variables::{
    folder_path_for, inherited_headers, request_auth, request_scope, with_inherited_headers,
};

/// Short, scoped access to the app's data while a request runs.
pub trait DataAccess {
    fn read<R>(&self, f: impl FnOnce(&AppData) -> R) -> R;
    fn write<R>(&self, f: impl FnOnce(&mut AppData) -> R) -> R;
}

impl DataAccess for std::cell::RefCell<AppData> {
    fn read<R>(&self, f: impl FnOnce(&AppData) -> R) -> R {
        f(&self.borrow())
    }
    fn write<R>(&self, f: impl FnOnce(&mut AppData) -> R) -> R {
        f(&mut self.borrow_mut())
    }
}

/// What running a request produced.
#[derive(Debug, Clone, PartialEq)]
pub struct RunOutcome {
    /// The response, or the error shown as one (status 0).
    pub response: ResponseData,
    /// What each capture stored, for the Capture tab.
    pub capture_results: Vec<CaptureResult>,
    /// Test results, logs and errors of the scripts.
    pub report: ScriptReport,
    /// The request as it went out: auth resolved and pre-request scripts
    /// applied (the request as written when a script failed).
    pub sent: RequestState,
    /// The variables it was sent with, after the pre-request scripts.
    pub scope: Option<Environment>,
}

impl RunOutcome {
    /// Whether the request "passed": a response arrived with a status below
    /// 400, no script failed and every test passed.
    pub fn passed(&self) -> bool {
        self.response.status != 0
            && self.response.status < 400
            && self.report.errors.is_empty()
            && self.report.tests.iter().all(|t| t.error.is_none())
    }
}

/// Runs `request` end to end (see the module docs). `saved_id` is the id
/// of the saved request it came from, which decides its collection; `None`
/// for a draft. With `record`, the request is added to the history.
pub async fn run_request(
    data: &impl DataAccess,
    clients: &Clients,
    request: RequestState,
    saved_id: Option<&str>,
    record: bool,
) -> RunOutcome {
    let at = |data: &AppData| folder_path_for(data, saved_id);
    if request.is_websocket() {
        let response = SendError::Body(
            "this is a WebSocket request. Open it in Velvet and press Connect.".to_string(),
        )
        .to_response();
        return RunOutcome {
            response,
            capture_results: Vec::new(),
            report: ScriptReport::default(),
            sent: request,
            scope: None,
        };
    }
    let mut req = request;
    // History entries have no collection, so they keep the resolved auth
    // and the headers their folders add.
    data.read(|d| {
        let at = at(d);
        req.auth = request_auth(d, at.as_deref(), &req.auth);
        let own = std::mem::take(&mut req.headers);
        req.headers = with_inherited_headers(inherited_headers(d, at.as_deref()), own);
    });
    let mut report = ScriptReport::default();
    // History keeps the request as written: its scripts run again when it
    // is sent from there.
    let as_written = req.clone();

    // Pre-request scripts (the collection's, then the request's) run on a
    // copy of the request and variables, off the async thread; their
    // variable changes are applied before sending.
    let mut script_error = None;
    let pre = data.read(|d| scripts_for(d, at(d).as_deref(), &req, Phase::PreRequest));
    if !pre.is_empty() {
        let vars = data.read(|d| ScriptVars::from_app(d, at(d).as_deref()));
        let run = run_scripts_async(Phase::PreRequest, pre, req.clone(), None, vars).await;
        data.write(|d| {
            let c = at(d);
            apply_changes(d, c.as_deref(), &run.changes)
        });
        if run.failed() {
            script_error = Some(run.report.errors.join("\n"));
        } else {
            req = run.request;
        }
        report.extend(run.report);
    }

    let scope = data.read(|d| request_scope(d, at(d).as_deref()));
    let sent = req.clone();
    let response = match script_error {
        Some(error) => SendError::Script(error).to_response(),
        None => match send_request(clients, req, scope.clone()).await {
            Ok(response) => response,
            Err(err) => err.to_response(),
        },
    };

    // Looked up again: the request may have moved while it ran.
    let capture_results = if sent.captures.is_empty() {
        Vec::new()
    } else {
        data.write(|d| {
            let c = at(d);
            apply_captures(d, c.as_deref(), &sent.captures, &response)
        })
    };

    // Post-response scripts, after captures so they can see and override
    // what the captures stored. Nothing to test when no response arrived.
    if response.status != 0 {
        let post = data.read(|d| scripts_for(d, at(d).as_deref(), &sent, Phase::PostResponse));
        if !post.is_empty() {
            let vars = data.read(|d| ScriptVars::from_app(d, at(d).as_deref()));
            let run = run_scripts_async(
                Phase::PostResponse,
                post,
                sent.clone(),
                Some(response.clone()),
                vars,
            )
            .await;
            data.write(|d| {
                let c = at(d);
                apply_changes(d, c.as_deref(), &run.changes)
            });
            report.extend(run.report);
        }
    }

    if record {
        data.write(|d| record_history(&mut d.history, as_written, response.clone()));
    }
    RunOutcome {
        response,
        capture_results,
        report,
        sent,
        scope,
    }
}

/// Where a variable lives, by name, so a change made on a copy of the data
/// can be applied to a fresher copy (see [`variable_edits`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VarOwner {
    Environment(String),
    /// A collection or a folder in it, by the names on its path: the
    /// collection's first.
    Collection(Vec<String>),
    /// The workspace's global variables.
    Globals,
}

/// A variable whose current value changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarEdit {
    pub owner: VarOwner,
    /// Which of the lists with that owner name, counting from 0, in case two
    /// environments or collections share a name.
    pub owner_nth: usize,
    pub key: String,
    /// Which of the variables with that key in the list, counting from 0.
    pub nth: usize,
    pub current_value: String,
}

/// Numbers each item by how many earlier items share its name.
fn nth_of<T: PartialEq + Clone>(names: impl Iterator<Item = T>) -> Vec<(T, usize)> {
    let mut seen: Vec<T> = Vec::new();
    names
        .map(|name| {
            let n = seen.iter().filter(|s| **s == name).count();
            seen.push(name.clone());
            (name, n)
        })
        .collect()
}

fn var_lists(app: &AppData) -> Vec<(VarOwner, &Vec<EnvVariable>)> {
    fn walk<'a>(
        items: &'a [crate::models::CollectionItem],
        path: &mut Vec<String>,
        lists: &mut Vec<(VarOwner, &'a Vec<EnvVariable>)>,
    ) {
        for item in items {
            if let crate::models::CollectionItem::Folder {
                name,
                variables,
                items,
                ..
            } = item
            {
                path.push(name.clone());
                lists.push((VarOwner::Collection(path.clone()), variables));
                walk(items, path, lists);
                path.pop();
            }
        }
    }
    let mut lists: Vec<(VarOwner, &Vec<EnvVariable>)> = app
        .environments
        .iter()
        .map(|e| (VarOwner::Environment(e.name.clone()), &e.variables))
        .collect();
    walk(&app.collections, &mut Vec::new(), &mut lists);
    lists.push((VarOwner::Globals, &app.globals));
    lists
}

/// The variables of the folder at the name `path`, its collection first.
fn folder_vars_mut<'a>(
    items: &'a mut [crate::models::CollectionItem],
    path: &[String],
) -> Vec<&'a mut Vec<EnvVariable>> {
    let Some((first, rest)) = path.split_first() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for item in items {
        if let crate::models::CollectionItem::Folder {
            name,
            variables,
            items,
            ..
        } = item
        {
            if name != first {
                continue;
            }
            if rest.is_empty() {
                found.push(variables);
            } else {
                found.extend(folder_vars_mut(items, rest));
            }
        }
    }
    found
}

/// The owner of the folder at index path `at`, and which of the folders
/// with the same name path it is (see [`VarEdit::owner_nth`]).
pub fn folder_owner(
    items: &[crate::models::CollectionItem],
    at: &[usize],
) -> Option<(VarOwner, usize)> {
    fn walk(
        items: &[crate::models::CollectionItem],
        index: &mut Vec<usize>,
        names: &mut Vec<String>,
        at: &[usize],
        found: &mut Vec<(Vec<String>, bool)>,
    ) {
        for (i, item) in items.iter().enumerate() {
            if let crate::models::CollectionItem::Folder { name, items, .. } = item {
                index.push(i);
                names.push(name.clone());
                found.push((names.clone(), index.as_slice() == at));
                walk(items, index, names, at, found);
                names.pop();
                index.pop();
            }
        }
    }
    let mut found = Vec::new();
    walk(items, &mut Vec::new(), &mut Vec::new(), at, &mut found);
    let pos = found.iter().position(|(_, here)| *here)?;
    let names = found[pos].0.clone();
    let nth = found[..pos].iter().filter(|(n, _)| *n == names).count();
    Some((VarOwner::Collection(names), nth))
}

/// The variables whose current value is different in `after` than in
/// `before` (new ones included), so velvet-cli can apply what captures and
/// scripts did to the data file even when the file changed meanwhile.
pub fn variable_edits(before: &AppData, after: &AppData) -> Vec<VarEdit> {
    let old = var_lists(before);
    let old_ids = nth_of(old.iter().map(|(o, _)| o.clone()));
    let new = var_lists(after);
    let new_ids = nth_of(new.iter().map(|(o, _)| o.clone()));
    let mut edits = Vec::new();
    for ((_, vars), (owner, owner_nth)) in new.iter().zip(new_ids) {
        let previous = old_ids
            .iter()
            .position(|id| id.0 == owner && id.1 == owner_nth)
            .map(|i| old[i].1);
        let was_keys = previous.map(|p| nth_of(p.iter().map(|v| v.key.as_str())));
        for (var, (key, nth)) in vars.iter().zip(nth_of(vars.iter().map(|v| v.key.as_str()))) {
            let was = match (previous, &was_keys) {
                (Some(p), Some(keys)) => keys
                    .iter()
                    .position(|k| k.0 == key && k.1 == nth)
                    .map(|i| &p[i]),
                _ => None,
            };
            if was.map(|w| &w.current_value) != Some(&var.current_value) {
                edits.push(VarEdit {
                    owner: owner.clone(),
                    owner_nth,
                    key: var.key.clone(),
                    nth,
                    current_value: var.current_value.clone(),
                });
            }
        }
    }
    edits
}

/// Applies [`variable_edits`] to `app`, adding variables that aren't
/// there. Edits for an environment or folder that no longer exists are
/// dropped.
pub fn apply_variable_edits(app: &mut AppData, edits: &[VarEdit]) {
    for edit in edits {
        let vars = match &edit.owner {
            VarOwner::Environment(name) => app
                .environments
                .iter_mut()
                .filter(|e| e.name == *name)
                .nth(edit.owner_nth)
                .map(|e| &mut e.variables),
            VarOwner::Collection(path) => folder_vars_mut(&mut app.collections, path)
                .into_iter()
                .nth(edit.owner_nth),
            VarOwner::Globals => Some(&mut app.globals),
        };
        let Some(vars) = vars else { continue };
        match vars.iter_mut().filter(|v| v.key == edit.key).nth(edit.nth) {
            Some(var) => var.current_value = edit.current_value.clone(),
            None => vars.push(EnvVariable {
                current_value: edit.current_value.clone(),
                ..EnvVariable::new(edit.key.clone(), "")
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        AuthConfig, AuthType, CaptureSource, CollectionItem, Environment, HttpMethod,
        ResponseCapture,
    };
    use std::cell::RefCell;

    /// A local server that answers each request with the next of `replies`
    /// and hands back what it received.
    async fn server(replies: Vec<&'static str>) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            let mut seen = Vec::new();
            for reply in replies {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut buf = [0u8; 2048];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = stream.read(&mut buf).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&buf[..n]);
                }
                let body = reply.as_bytes();
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).await.unwrap();
                stream.write_all(body).await.unwrap();
                stream.flush().await.unwrap();
                seen.push(String::from_utf8_lossy(&request).into_owned());
            }
            seen
        });
        (url, task)
    }

    fn clients() -> Clients {
        Clients::build(&Default::default(), None).unwrap()
    }

    #[tokio::test]
    async fn a_capture_feeds_the_next_request_and_both_go_to_history() {
        let (url, server) = server(vec![r#"{"token":"t-42"}"#, r#"{"ok":true}"#]).await;

        let mut login = RequestState::new(HttpMethod::POST);
        login.id = "login".into();
        login.url = "{{base}}/login".into();
        login.auth = AuthConfig::default();
        login.captures = vec![ResponseCapture {
            variable: "token".into(),
            source: CaptureSource::Body,
            path: "$.token".into(),
            enabled: true,
        }];
        let mut me = RequestState::new(HttpMethod::GET);
        me.id = "me".into();
        me.url = "{{base}}/me".into();
        // Inherits the collection's bearer auth.
        me.auth = AuthConfig::inherit();
        me.scripts.post_response = r#"test("is ok", res.status == 200);"#.into();

        let mut env = Environment::new("dev");
        env.is_active = true;
        env.variables.push(EnvVariable::new("base", url.as_str()));
        let app = AppData {
            environments: vec![env],
            collections: vec![CollectionItem::Folder {
                name: "API".into(),
                items: vec![
                    CollectionItem::Request("Login".into(), login.clone()),
                    CollectionItem::Request("Me".into(), me.clone()),
                ],
                source_url: None,
                variables: Vec::new(),
                auth: AuthConfig {
                    auth_type: AuthType::Bearer,
                    bearer_token: "{{token}}".into(),
                    ..AuthConfig::default()
                },
                path: None,
                scripts: Default::default(),
                headers: Vec::new(),
                description: String::new(),
            }],
            ..AppData::default()
        };
        let data = RefCell::new(app);
        let before = data.borrow().clone();

        let first = run_request(&data, &clients(), login, Some("login"), true).await;
        assert_eq!(first.response.status, 200);
        assert_eq!(first.capture_results[0].value, Ok("t-42".to_string()));
        let second = run_request(&data, &clients(), me, Some("me"), true).await;
        assert!(second.passed(), "{:?}", second.report);
        assert_eq!(second.report.tests.len(), 1);

        let seen = server.await.unwrap();
        assert!(seen[1]
            .to_ascii_lowercase()
            .contains("authorization: bearer t-42"));
        assert_eq!(data.borrow().history.len(), 2);

        let edits = variable_edits(&before, &data.borrow());
        assert_eq!(
            edits,
            vec![VarEdit {
                owner: VarOwner::Environment("dev".into()),
                owner_nth: 0,
                key: "token".into(),
                nth: 0,
                current_value: "t-42".into(),
            }]
        );
        let mut fresh = before.clone();
        apply_variable_edits(&mut fresh, &edits);
        assert_eq!(fresh.environments[0].value_of("token"), Some("t-42"));
    }

    #[tokio::test]
    async fn a_failing_pre_request_script_stops_the_send() {
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = "http://127.0.0.1:9/never".into();
        req.scripts.pre_request = "throw \"nope\";".into();
        let data = RefCell::new(AppData::default());
        let out = run_request(&data, &clients(), req, None, false).await;
        assert_eq!(out.response.status, 0);
        assert!(out.response.body.contains("script failed"));
        assert!(!out.passed());
        assert!(data.borrow().history.is_empty());
    }

    #[test]
    fn edits_to_a_sub_folder_variable_are_kept() {
        let folder = |name: &str, items, variables| CollectionItem::Folder {
            name: name.into(),
            items,
            source_url: None,
            variables,
            auth: AuthConfig::default(),
            path: None,
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        };
        let before = AppData {
            collections: vec![folder(
                "API",
                vec![folder(
                    "Auth",
                    Vec::new(),
                    vec![EnvVariable::new("token", "")],
                )],
                Vec::new(),
            )],
            ..AppData::default()
        };
        let mut after = before.clone();
        let vars = folder_vars_mut(&mut after.collections, &["API".into(), "Auth".into()]);
        vars.into_iter().next().unwrap()[0].current_value = "t-1".into();

        let edits = variable_edits(&before, &after);
        assert_eq!(
            edits,
            vec![VarEdit {
                owner: VarOwner::Collection(vec!["API".into(), "Auth".into()]),
                owner_nth: 0,
                key: "token".into(),
                nth: 0,
                current_value: "t-1".into(),
            }]
        );
        let mut fresh = before.clone();
        apply_variable_edits(&mut fresh, &edits);
        let vars = folder_vars_mut(&mut fresh.collections, &["API".into(), "Auth".into()]);
        assert_eq!(vars.into_iter().next().unwrap()[0].current_value, "t-1");
    }

    fn env(name: &str, vars: &[(&str, &str)]) -> Environment {
        Environment {
            name: name.into(),
            variables: vars
                .iter()
                .map(|(k, v)| EnvVariable {
                    current_value: v.to_string(),
                    ..EnvVariable::new(k.to_string(), "")
                })
                .collect(),
            is_active: false,
        }
    }

    #[test]
    fn same_named_environments_keep_their_own_values() {
        let before = AppData {
            environments: vec![env("dev", &[("a", "1")]), env("dev", &[("a", "2")])],
            ..Default::default()
        };
        let mut after = before.clone();
        after.environments[1].variables[0].current_value = "3".into();
        let edits = variable_edits(&before, &after);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].owner_nth, 1);
        let mut fresh = before.clone();
        apply_variable_edits(&mut fresh, &edits);
        assert_eq!(fresh.environments[0].variables[0].current_value, "1");
        assert_eq!(fresh.environments[1].variables[0].current_value, "3");
    }

    #[test]
    fn a_duplicate_key_is_not_an_edit_unless_it_changed() {
        let before = AppData {
            environments: vec![env("dev", &[("a", "1"), ("a", "2")])],
            ..Default::default()
        };
        assert!(variable_edits(&before, &before.clone()).is_empty());
        let mut after = before.clone();
        after.environments[0].variables[0].current_value = "9".into();
        let edits = variable_edits(&before, &after);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].nth, 0);
        let mut fresh = before.clone();
        apply_variable_edits(&mut fresh, &edits);
        assert_eq!(fresh.environments[0].variables[0].current_value, "9");
        assert_eq!(fresh.environments[0].variables[1].current_value, "2");
    }

    #[test]
    fn same_named_folders_are_told_apart() {
        let folder = |name: &str, variables| CollectionItem::Folder {
            name: name.into(),
            items: Vec::new(),
            source_url: None,
            variables,
            auth: AuthConfig::default(),
            path: None,
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        };
        let before = AppData {
            collections: vec![
                folder("API", vec![EnvVariable::new("a", "")]),
                folder("API", vec![EnvVariable::new("a", "")]),
            ],
            ..AppData::default()
        };
        let mut after = before.clone();
        if let CollectionItem::Folder { variables, .. } = &mut after.collections[1] {
            variables[0].current_value = "x".into();
        }
        let edits = variable_edits(&before, &after);
        assert_eq!(edits.len(), 1);
        assert_eq!(
            folder_owner(&before.collections, &[1]),
            Some((edits[0].owner.clone(), edits[0].owner_nth))
        );
        let mut fresh = before.clone();
        apply_variable_edits(&mut fresh, &edits);
        assert_eq!(fresh, after);
    }
}
