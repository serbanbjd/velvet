//! Pre-request and post-response scripts, written in [Rhai](https://rhai.rs).
//!
//! A request (and the collection it is saved in) can have a script that runs
//! before it is sent and one that runs after the response arrives. Scripts
//! see these values:
//!
//! | Name         | What it is                                                     |
//! |--------------|----------------------------------------------------------------|
//! | `req`        | The request. Changeable before sending, read-only afterwards.  |
//! | `res`        | The response (post-response scripts only).                     |
//! | `env`        | The active environment's variables.                            |
//! | `collection` | The variables of the request's collection.                     |
//! | `vars`       | Variables as `{{name}}` sees them (environment, then collection). |
//!
//! and these functions: `test(name, || ...)`, `test(name, condition)`,
//! `assert(condition)`, `assert(condition, message)`, `assert_eq(a, b)`,
//! `assert_ne(a, b)`, `print(...)`, `parse_json(text)`, `to_json(value)`,
//! `sha256(text)`, `hmac_sha256(key, text)`, `base64_encode(text)`,
//! `base64_decode(text)`, `uuid()` and `unix_time()` / `unix_time_ms()`.
//! The full list is in `docs/scripting.md`.
//!
//! The API is small on purpose, and close enough to Postman's `pm.*` and
//! Bruno's `bru.*`/`req`/`res` that an importer can translate their common
//! calls (`pm.environment.set` → `env.set`, `pm.response.json()` →
//! `res.json()`, `bru.setEnvVar` → `env.set`, `pm.test` → `test`, ...).
//!
//! Scripts run in a sandbox: Rhai has no file, network or process access,
//! `eval` and `import` are disabled, and each run is limited in operations,
//! time, call depth and data size. A script works on copies of the request
//! and variables ([`ScriptVars`]); the caller applies the variable changes it
//! made ([`apply_changes`]) once it has finished, so scripts can run off the
//! UI thread.

use crate::models::{
    build_url_with_rows, enabled_pairs, params_from_url, split_url, sync_path_params, AppData,
    BodyType, CollectionItem, EnvVariable, Environment, HttpMethod, KeyValue, RequestState,
    ResponseData, ScriptReport, TestResult,
};
use crate::variables::{collection_variables, variables_of, variables_of_mut, VarSource};
use base64::Engine as _;
use rhai::{Dynamic, Engine, EvalAltResult, FnPtr, ImmutableString, Map, NativeCallContext, Scope};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How many Rhai operations one script may run.
pub const MAX_OPERATIONS: u64 = 5_000_000;
/// How long one script may run.
pub const TIME_LIMIT: Duration = Duration::from_secs(3);
/// The largest string a script may build (response bodies included).
const MAX_STRING_SIZE: usize = 64 * 1024 * 1024;
const MAX_COLLECTION_SIZE: usize = 1_000_000;
/// The longest `print`/`debug` line kept; longer ones are cut.
pub const MAX_LOG_LINE: usize = 64 * 1024;
/// How much `print`/`debug` output one run keeps, in bytes and in lines.
/// Past either, one note says the rest was dropped.
pub const MAX_LOG_BYTES: usize = 1024 * 1024;
pub const MAX_LOG_LINES: usize = 10_000;

/// When a script runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    PreRequest,
    PostResponse,
}

impl Phase {
    fn label(self) -> &'static str {
        match self {
            Phase::PreRequest => "pre-request",
            Phase::PostResponse => "post-response",
        }
    }
}

/// The variables a script can read and set, copied out of the app's data.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScriptVars {
    /// The active environment's variables; `None` with no active environment.
    pub environment: Option<Vec<EnvVariable>>,
    /// The request's collection variables; `None` for a draft.
    pub collection: Option<Vec<EnvVariable>>,
    /// The variables of each folder between the collection and the
    /// request, outermost first (see [`VarTarget::Folder`]).
    pub folders: Vec<Vec<EnvVariable>>,
    /// What every request sees below its collection, lowest first: its
    /// collection's `.env` values, then the workspace's globals. Read only.
    pub base: Vec<EnvVariable>,
}

impl ScriptVars {
    /// The variables a request in the folder at `at` (an index path into
    /// `app.collections`, `None` for a draft) sees.
    pub fn from_app(app: &AppData, at: Option<&[usize]>) -> Self {
        let at = at.unwrap_or_default();
        let mut folders = Vec::new();
        for depth in 2..=at.len() {
            // One entry per depth, so [`VarTarget::Folder`] maps back to it.
            folders.push(
                variables_of(app, &VarSource::Collection(at[..depth].to_vec()))
                    .cloned()
                    .unwrap_or_default(),
            );
        }
        Self {
            environment: app
                .environments
                .iter()
                .find(|e| e.is_active)
                .map(|e| e.variables.clone()),
            collection: at.first().map(|&i| collection_variables(app, i).to_vec()),
            folders,
            base: {
                let at = (!at.is_empty()).then_some(at);
                let mut base = crate::variables::dotenv_of(&app.collections, at);
                base.extend(app.globals.iter().cloned());
                base
            },
        }
    }

    fn list(&self, target: VarTarget) -> Option<&Vec<EnvVariable>> {
        match target {
            VarTarget::Environment => self.environment.as_ref(),
            VarTarget::Collection => self.collection.as_ref(),
            VarTarget::Folder(i) => self.folders.get(i),
        }
    }

    fn list_mut(&mut self, target: VarTarget) -> Option<&mut Vec<EnvVariable>> {
        match target {
            VarTarget::Environment => self.environment.as_mut(),
            VarTarget::Collection => self.collection.as_mut(),
            VarTarget::Folder(i) => self.folders.get_mut(i),
        }
    }

    fn get(&self, target: VarTarget, name: &str) -> Option<&str> {
        find(self.list(target)?, name).map(EnvVariable::effective_value)
    }

    /// Where `{{name}}` is defined: the environment first, then the
    /// nearest folder, then the collection, like sending.
    fn defined_in(&self, name: &str) -> Option<VarTarget> {
        std::iter::once(VarTarget::Environment)
            .chain((0..self.folders.len()).rev().map(VarTarget::Folder))
            .chain(std::iter::once(VarTarget::Collection))
            .find(|&t| self.get(t, name).is_some())
    }

    /// One variable set for `{{name}}` resolution, with the environment's
    /// values winning (see `variables::request_scope`).
    fn scope(&self) -> Environment {
        let mut scope = Environment::new("");
        scope.is_active = true;
        scope.variables.extend(self.base.iter().cloned());
        if let Some(list) = self.list(VarTarget::Collection) {
            scope.variables.extend(list.iter().cloned());
        }
        scope
            .variables
            .extend(self.folders.iter().flatten().cloned());
        if let Some(list) = self.list(VarTarget::Environment) {
            scope.variables.extend(list.iter().cloned());
        }
        scope
    }
}

fn find<'a>(vars: &'a [EnvVariable], name: &str) -> Option<&'a EnvVariable> {
    vars.iter().rev().find(|v| v.enabled && v.key == name)
}

/// Which variable list a change goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarTarget {
    Environment,
    Collection,
    /// A folder between the collection and the request, by its place in
    /// [`ScriptVars::folders`] (0 is the outermost, at depth 2).
    Folder(usize),
}

/// A variable a script set (`Some`) or unset (`None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarChange {
    pub target: VarTarget,
    pub name: String,
    pub value: Option<String>,
}

/// Sets the current value of the variable `name` in `vars`, adding it when
/// there is none; `None` clears the current value so the initial value is
/// used again. A variable is never removed, so its secret flag and
/// description survive an unset.
fn set_in(vars: &mut Vec<EnvVariable>, name: &str, value: Option<&str>) {
    let existing = vars.iter().rposition(|v| v.enabled && v.key == name);
    match (existing, value) {
        (Some(i), Some(value)) => vars[i].current_value = value.to_string(),
        (None, Some(value)) => vars.push(EnvVariable {
            current_value: value.to_string(),
            ..EnvVariable::new(name, "")
        }),
        (Some(i), None) => vars[i].current_value.clear(),
        (None, None) => {}
    }
}

/// Applies a script's variable changes to the app's data: environment
/// changes to the active environment, collection changes to the collection
/// of the folder at `at`. A change with nowhere to go (the environment was
/// switched off while the request ran) is dropped.
pub fn apply_changes(app: &mut AppData, at: Option<&[usize]>, changes: &[VarChange]) {
    for change in changes {
        let source = match change.target {
            VarTarget::Environment => app
                .environments
                .iter()
                .position(|e| e.is_active)
                .map(VarSource::Environment),
            VarTarget::Collection => at
                .and_then(|at| at.first())
                .map(|&i| VarSource::Collection(vec![i])),
            VarTarget::Folder(i) => at
                .filter(|at| at.len() >= i + 2)
                .map(|at| VarSource::Collection(at[..i + 2].to_vec())),
        };
        if let Some(vars) = source.and_then(|s| variables_of_mut(app, &s)) {
            set_in(vars, &change.name, change.value.as_deref());
        }
    }
}

/// The scripts to run for a request in the folder at `at`, in order: the
/// collection's, each folder's down to the request, then the request's own.
/// Empty scripts are left out.
pub fn scripts_for(
    app: &AppData,
    at: Option<&[usize]>,
    request: &RequestState,
    phase: Phase,
) -> Vec<(String, String)> {
    let pick = |scripts: &crate::models::RequestScripts| match phase {
        Phase::PreRequest => scripts.pre_request.clone(),
        Phase::PostResponse => scripts.post_response.clone(),
    };
    let mut list = Vec::new();
    let at = at.unwrap_or_default();
    for depth in 1..=at.len() {
        if let Some(CollectionItem::Folder { scripts, name, .. }) =
            crate::collections::item_at(&app.collections, &at[..depth])
        {
            let label = if depth == 1 {
                format!("Collection {} script", phase.label())
            } else {
                format!("Folder \"{name}\" {} script", phase.label())
            };
            list.push((label, pick(scripts)));
        }
    }
    list.push((
        format!("{} script", capitalize(phase.label())),
        pick(&request.scripts),
    ));
    list.retain(|(_, source)| !source.trim().is_empty());
    list
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// What running a phase's scripts did.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptRun {
    /// The request as the scripts left it (only pre-request scripts change it).
    pub request: RequestState,
    /// The variables as the scripts left them.
    pub vars: ScriptVars,
    /// The variable changes, in order, for [`apply_changes`].
    pub changes: Vec<VarChange>,
    pub report: ScriptReport,
}

impl ScriptRun {
    /// Whether a script failed. A failed pre-request script stops the send.
    pub fn failed(&self) -> bool {
        !self.report.errors.is_empty()
    }
}

/// Runs `scripts` (`(label, source)` pairs, see [`scripts_for`]) in order,
/// sharing the request and variables. Stops at the first script that fails.
pub fn run_scripts(
    phase: Phase,
    scripts: &[(String, String)],
    request: RequestState,
    response: Option<&ResponseData>,
    vars: ScriptVars,
) -> ScriptRun {
    let state = Rc::new(RefCell::new(State {
        phase,
        request,
        response: response.cloned(),
        vars,
        changes: Vec::new(),
        report: ScriptReport::default(),
        log_bytes: 0,
        log_full: false,
    }));
    for (label, source) in scripts {
        if let Err(err) = run_one(&state, source) {
            state
                .borrow_mut()
                .report
                .errors
                .push(format!("{label}: {}", describe(&err)));
            break;
        }
    }
    let state = Rc::try_unwrap(state)
        .map(RefCell::into_inner)
        // A script kept a handle alive (it can't outlive the engine, but
        // take a copy rather than panic if it ever did).
        .unwrap_or_else(|rc| rc.borrow().clone());
    ScriptRun {
        request: state.request,
        vars: state.vars,
        changes: state.changes,
        report: state.report,
    }
}

/// [`run_scripts`] on a blocking thread, so a slow script doesn't hold up
/// the async runtime (or the UI).
pub async fn run_scripts_async(
    phase: Phase,
    scripts: Vec<(String, String)>,
    request: RequestState,
    response: Option<ResponseData>,
    vars: ScriptVars,
) -> ScriptRun {
    let fallback = request.clone();
    let fallback_vars = vars.clone();
    tokio::task::spawn_blocking(move || {
        run_scripts(phase, &scripts, request, response.as_ref(), vars)
    })
    .await
    .unwrap_or_else(|err| ScriptRun {
        request: fallback,
        vars: fallback_vars,
        changes: Vec::new(),
        report: ScriptReport {
            errors: vec![format!("The script stopped unexpectedly: {err}")],
            ..ScriptReport::default()
        },
    })
}

// ------------------------------------------------------------------ engine

#[derive(Clone)]
struct State {
    phase: Phase,
    request: RequestState,
    response: Option<ResponseData>,
    vars: ScriptVars,
    changes: Vec<VarChange>,
    report: ScriptReport,
    /// Bytes of `print`/`debug` output kept so far.
    log_bytes: usize,
    /// Set once the log limit is reached: later output is dropped.
    log_full: bool,
}

impl State {
    /// Keeps a `print`/`debug` line, within the log limits, so a script
    /// printing in a loop can't use up the app's memory.
    fn log(&mut self, text: &str) {
        if self.log_full {
            return;
        }
        if self.log_bytes >= MAX_LOG_BYTES || self.report.logs.len() >= MAX_LOG_LINES {
            self.log_full = true;
            self.report.logs.push(format!(
                "(log output truncated: scripts may print up to {MAX_LOG_LINES} lines or {} KiB)",
                MAX_LOG_BYTES / 1024
            ));
            return;
        }
        let room = MAX_LOG_LINE.min(MAX_LOG_BYTES - self.log_bytes);
        let line = if text.len() > room {
            let mut end = room;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            format!("{}… ({} bytes, cut)", &text[..end], text.len())
        } else {
            text.to_string()
        };
        self.log_bytes += line.len();
        self.report.logs.push(line);
    }
}

type Shared = Rc<RefCell<State>>;
type Fallible<T> = Result<T, Box<EvalAltResult>>;

fn run_one(state: &Shared, source: &str) -> Fallible<()> {
    let engine = engine(state);
    let mut scope = Scope::new();
    // Not a constant: Rhai refuses property assignments (`req.url = ...`)
    // on constants.
    scope.push("req", RequestApi(state.clone()));
    if state.borrow().phase == Phase::PostResponse {
        scope.push_constant("res", ResponseApi(state.clone()));
    }
    scope.push_constant("env", VarsApi(state.clone(), VarsKind::Environment));
    scope.push_constant("collection", VarsApi(state.clone(), VarsKind::Collection));
    scope.push_constant("vars", VarsApi(state.clone(), VarsKind::Resolved));
    engine.run_with_scope(&mut scope, source)
}

/// A sandboxed engine with Velvet's API registered.
fn engine(state: &Shared) -> Engine {
    let mut engine = Engine::new();
    engine
        .set_max_operations(MAX_OPERATIONS)
        .set_max_call_levels(48)
        .set_max_expr_depths(64, 32)
        .set_max_string_size(MAX_STRING_SIZE)
        .set_max_array_size(MAX_COLLECTION_SIZE)
        .set_max_map_size(MAX_COLLECTION_SIZE)
        .set_max_modules(0)
        .set_module_resolver(rhai::module_resolvers::DummyModuleResolver::new())
        .disable_symbol("eval");
    let start = Instant::now();
    engine.on_progress(move |_| (start.elapsed() > TIME_LIMIT).then_some(Dynamic::UNIT));

    let logs = state.clone();
    engine.on_print(move |text| logs.borrow_mut().log(text));
    let logs = state.clone();
    engine.on_debug(move |text, _, _| logs.borrow_mut().log(text));

    register_request(&mut engine);
    register_response(&mut engine);
    register_vars(&mut engine);
    register_tests(&mut engine, state);
    register_helpers(&mut engine);
    engine
}

/// A readable message for a script error: limits in plain words, runtime
/// errors (`throw`, failed asserts) as their message.
fn describe(err: &EvalAltResult) -> String {
    match err {
        EvalAltResult::ErrorTooManyOperations(_) => {
            format!("The script ran too many operations (the limit is {MAX_OPERATIONS})")
        }
        EvalAltResult::ErrorTerminated(..) => format!(
            "The script ran longer than {} seconds",
            TIME_LIMIT.as_secs()
        ),
        _ => err.to_string(),
    }
}

/// The message of an error raised inside `test(...)`: what was thrown,
/// without the call-stack wrapping.
fn failure_message(err: &EvalAltResult) -> String {
    match err {
        EvalAltResult::ErrorInFunctionCall(_, _, inner, _) => failure_message(inner),
        EvalAltResult::ErrorRuntime(value, _) if !value.is_unit() => value.to_string(),
        other => describe(other),
    }
}

/// Errors that end the whole script even inside `test(...)`.
fn is_fatal(err: &EvalAltResult) -> bool {
    match err {
        EvalAltResult::ErrorInFunctionCall(_, _, inner, _) => is_fatal(inner),
        EvalAltResult::ErrorTooManyOperations(_)
        | EvalAltResult::ErrorTerminated(..)
        | EvalAltResult::ErrorDataTooLarge(..)
        | EvalAltResult::ErrorStackOverflow(_) => true,
        _ => false,
    }
}

fn fail<T>(message: impl Into<String>) -> Fallible<T> {
    Err(message.into().into())
}

/// A string, number or bool as variable text; maps and arrays as JSON.
fn to_text(value: &Dynamic) -> Fallible<String> {
    if value.is_unit() {
        return fail("The value is () (nothing). Use unset to remove a variable");
    }
    if value.is_map() || value.is_array() {
        let json: serde_json::Value = rhai::serde::from_dynamic(value)?;
        return Ok(json.to_string());
    }
    Ok(value.to_string())
}

/// `text` parsed as JSON into Rhai values (objects become maps).
fn json_to_dynamic(text: &str, what: &str) -> Fallible<Dynamic> {
    let json: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| Box::<EvalAltResult>::from(format!("{what} isn't JSON: {e}")))?;
    rhai::serde::to_dynamic(json)
}

fn header_value<'a>(
    headers: impl DoubleEndedIterator<Item = (&'a String, &'a String)>,
    name: &str,
) -> Dynamic {
    headers
        .rev()
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(name.trim()))
        .map(|(_, v)| Dynamic::from(v.clone()))
        .unwrap_or(Dynamic::UNIT)
}

fn header_map<'a>(headers: impl Iterator<Item = (&'a String, &'a String)>) -> Map {
    headers
        .filter(|(k, _)| !k.trim().is_empty())
        .map(|(k, v)| (k.trim().to_lowercase().into(), Dynamic::from(v.clone())))
        .collect()
}

/// The rows a script sees: the enabled ones, as `(key, value)`.
fn on_rows(rows: &[KeyValue]) -> impl DoubleEndedIterator<Item = (&String, &String)> {
    rows.iter()
        .filter(|r| r.enabled)
        .map(|r| (&r.key, &r.value))
}

/// Sets the first enabled row named `name` (per `same`) to `value` and
/// drops the other enabled rows with that name, or adds a row. Disabled
/// rows are left alone.
fn set_row(rows: &mut Vec<KeyValue>, value: String, name: &str, same: impl Fn(&str) -> bool) {
    match rows.iter().position(|r| r.enabled && same(&r.key)) {
        Some(first) => {
            rows[first].value = value;
            let mut index = 0;
            rows.retain(|r| {
                let keep = index <= first || !r.enabled || !same(&r.key);
                index += 1;
                keep
            });
        }
        None => rows.push(KeyValue::new(name, value)),
    }
}

// ----------------------------------------------------------------- request

#[derive(Clone)]
struct RequestApi(Shared);

impl RequestApi {
    fn read<T>(&self, f: impl FnOnce(&RequestState) -> T) -> T {
        f(&self.0.borrow().request)
    }

    /// Changes the request, which only pre-request scripts may do.
    fn write<T>(&self, f: impl FnOnce(&mut RequestState) -> Fallible<T>) -> Fallible<T> {
        let mut state = self.0.borrow_mut();
        if state.phase != Phase::PreRequest {
            return fail("The request was already sent; change it in a pre-request script");
        }
        f(&mut state.request)
    }
}

fn parse_method(method: &str) -> Fallible<HttpMethod> {
    Ok(match method.trim().to_ascii_uppercase().as_str() {
        "GET" => HttpMethod::GET,
        "POST" => HttpMethod::POST,
        "PUT" => HttpMethod::PUT,
        "DELETE" => HttpMethod::DELETE,
        "PATCH" => HttpMethod::PATCH,
        "HEAD" => HttpMethod::HEAD,
        "OPTIONS" => HttpMethod::OPTIONS,
        other => return fail(format!("Velvet can't send {other} requests")),
    })
}

fn method_name(method: &HttpMethod) -> &'static str {
    match method {
        HttpMethod::GET => "GET",
        HttpMethod::POST => "POST",
        HttpMethod::PUT => "PUT",
        HttpMethod::DELETE => "DELETE",
        HttpMethod::PATCH => "PATCH",
        HttpMethod::HEAD => "HEAD",
        HttpMethod::OPTIONS => "OPTIONS",
    }
}

/// Points the request at `url`, whose query becomes the params list.
fn set_url(request: &mut RequestState, url: &str) {
    request.params = params_from_url(&request.params, split_url(url).1);
    request.url = url.to_string();
    request.path_params = sync_path_params(url, &request.path_params);
}

fn set_params(request: &mut RequestState, params: Vec<KeyValue>) {
    let base = split_url(&request.url).0;
    request.url = build_url_with_rows(&base, &enabled_pairs(&params));
    request.params = params;
}

/// The body as scripts see it: a GraphQL body is the JSON it is sent as,
/// `{"query": ..., "variables": ...}` (without the variables while they
/// aren't valid JSON yet, as with `{{placeholders}}`). A form URL-encoded
/// body is its fields as sent (`a=1&b=2`). Multipart and file bodies have no
/// text, so they read as `""`, like no body.
fn body_text(q: &RequestState) -> String {
    match q.body.body_type {
        BodyType::Raw => q.body.raw_content.clone(),
        BodyType::UrlEncoded => q
            .body
            .url_encoded_fields
            .iter()
            .filter(|r| r.enabled && !r.key.is_empty())
            .map(|r| {
                format!(
                    "{}={}",
                    crate::snippet::form_encode(&r.key),
                    crate::snippet::form_encode(&r.value)
                )
            })
            .collect::<Vec<_>>()
            .join("&"),
        BodyType::GraphQL => {
            crate::models::graphql_json(&q.body.graphql_query, &q.body.graphql_variables)
                .or_else(|_| crate::models::graphql_json(&q.body.graphql_query, ""))
                .unwrap_or_default()
        }
        BodyType::None | BodyType::Multipart | BodyType::Binary => String::new(),
    }
}

/// The form fields a script assigned to a form URL-encoded body: a map's
/// entries (`#{ user: "y" }`), or `a=1&b=2` text, decoded.
fn form_fields(text: &str, from_map: bool) -> Fallible<Vec<KeyValue>> {
    if from_map {
        let json: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(text).map_err(|e| Box::<EvalAltResult>::from(e.to_string()))?;
        return Ok(json
            .into_iter()
            .map(|(k, v)| {
                let value = match v {
                    serde_json::Value::String(s) => s,
                    serde_json::Value::Null => String::new(),
                    other => other.to_string(),
                };
                KeyValue::new(k, value)
            })
            .collect());
    }
    Ok(text
        .split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (k, v) = part.split_once('=').unwrap_or((part, ""));
            KeyValue::new(
                crate::models::percent_decode(k),
                crate::models::percent_decode(v),
            )
        })
        .collect())
}

/// Sets the body from a script. A GraphQL body takes `#{ query, variables }`
/// (or that as JSON text) and stays GraphQL. A form URL-encoded body takes a
/// map or `a=1&b=2` text as its fields (fields that are off stay, off).
/// Multipart and file bodies can't be set from text, so that is an error
/// rather than a change that would not be sent. A map or array sent as JSON
/// (`as_json`) gets `Content-Type: application/json` unless the request
/// already has a Content-Type.
fn set_body_text(
    q: &mut RequestState,
    text: String,
    from_map: bool,
    as_json: bool,
) -> Fallible<()> {
    match q.body.body_type {
        BodyType::None | BodyType::Raw => {
            q.body.raw_content = text;
            q.body.body_type = BodyType::Raw;
            let has_type =
                on_rows(&q.headers).any(|(k, _)| k.trim().eq_ignore_ascii_case("content-type"));
            if as_json && !has_type {
                q.headers
                    .push(KeyValue::new("Content-Type", "application/json"));
            }
            return Ok(());
        }
        BodyType::UrlEncoded => {
            let mut fields = form_fields(&text, from_map)?;
            fields.extend(
                q.body
                    .url_encoded_fields
                    .iter()
                    .filter(|r| !r.enabled)
                    .cloned(),
            );
            q.body.url_encoded_fields = fields;
            return Ok(());
        }
        BodyType::Multipart => {
            return fail("req.body can't change a multipart body; switch the request's body to Raw or Form URL-encoded");
        }
        BodyType::Binary => {
            return fail("req.body can't change a file body; switch the request's body to Raw");
        }
        BodyType::GraphQL => {}
    }
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let Some(query) = parsed["query"].as_str() else {
        return fail("A GraphQL body takes #{ query: \"...\", variables: #{...} }");
    };
    q.body.graphql_query = query.to_string();
    match parsed.get("variables") {
        Some(serde_json::Value::Null) => q.body.graphql_variables = String::new(),
        Some(vars) => {
            q.body.graphql_variables = serde_json::to_string_pretty(vars).unwrap_or_default()
        }
        // Scripts don't see variables that aren't JSON yet (`{{id}}` not in
        // quotes), so a body written back without them keeps them.
        None => {
            let readable = q.body.graphql_variables.trim().is_empty()
                || serde_json::from_str::<serde_json::Value>(&q.body.graphql_variables).is_ok();
            if readable {
                q.body.graphql_variables = String::new();
            }
        }
    }
    Ok(())
}

fn register_request(engine: &mut Engine) {
    engine
        .register_type_with_name::<RequestApi>("Request")
        .register_get("name", |r: &mut RequestApi| r.read(|q| q.name.clone()))
        .register_get("method", |r: &mut RequestApi| {
            r.read(|q| method_name(&q.method).to_string())
        })
        .register_set("method", |r: &mut RequestApi, method: ImmutableString| {
            r.write(|q| {
                q.method = parse_method(&method)?;
                Ok(())
            })
        })
        .register_get("url", |r: &mut RequestApi| r.read(|q| q.url.clone()))
        .register_set("url", |r: &mut RequestApi, url: ImmutableString| {
            r.write(|q| {
                set_url(q, &url);
                Ok(())
            })
        })
        .register_get("body", |r: &mut RequestApi| r.read(body_text))
        .register_set("body", |r: &mut RequestApi, body: Dynamic| {
            let from_map = body.is_map();
            let as_json = from_map || body.is_array();
            let text = if body.is_string() {
                body.to_string()
            } else {
                to_text(&body)?
            };
            r.write(|q| set_body_text(q, text, from_map, as_json))
        })
        .register_fn("json", |r: &mut RequestApi| {
            let body = r.read(body_text);
            json_to_dynamic(&body, "The request body")
        })
        .register_get("headers", |r: &mut RequestApi| {
            r.read(|q| header_map(on_rows(&q.headers)))
        })
        .register_fn("header", |r: &mut RequestApi, name: &str| {
            r.read(|q| header_value(on_rows(&q.headers), name))
        })
        .register_fn(
            "set_header",
            |r: &mut RequestApi, name: &str, value: Dynamic| {
                let value = to_text(&value)?;
                let name = name.trim().to_string();
                if name.is_empty() {
                    return fail("A header needs a name");
                }
                r.write(|q| {
                    set_row(&mut q.headers, value, &name, |k| {
                        k.trim().eq_ignore_ascii_case(&name)
                    });
                    Ok(())
                })
            },
        )
        .register_fn("remove_header", |r: &mut RequestApi, name: &str| {
            r.write(|q| {
                q.headers
                    .retain(|r| !r.enabled || !r.key.trim().eq_ignore_ascii_case(name.trim()));
                Ok(())
            })
        })
        .register_fn("param", |r: &mut RequestApi, name: &str| {
            r.read(|q| {
                on_rows(&q.params)
                    .rev()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| Dynamic::from(v.clone()))
                    .unwrap_or(Dynamic::UNIT)
            })
        })
        .register_fn(
            "set_param",
            |r: &mut RequestApi, name: &str, value: Dynamic| {
                let value = to_text(&value)?;
                r.write(|q| {
                    let mut params = q.params.clone();
                    set_row(&mut params, value, name, |k| k == name);
                    set_params(q, params);
                    Ok(())
                })
            },
        )
        .register_fn("remove_param", |r: &mut RequestApi, name: &str| {
            r.write(|q| {
                let params = q
                    .params
                    .iter()
                    .filter(|r| !r.enabled || r.key != name)
                    .cloned()
                    .collect();
                set_params(q, params);
                Ok(())
            })
        });
}

// ---------------------------------------------------------------- response

#[derive(Clone)]
struct ResponseApi(Shared);

impl ResponseApi {
    fn read<T>(&self, f: impl FnOnce(&ResponseData) -> T) -> Fallible<T> {
        match &self.0.borrow().response {
            Some(response) => Ok(f(response)),
            None => fail("There is no response"),
        }
    }
}

fn register_response(engine: &mut Engine) {
    engine
        .register_type_with_name::<ResponseApi>("Response")
        .register_get("status", |r: &mut ResponseApi| r.read(|s| s.status as i64))
        .register_get("status_text", |r: &mut ResponseApi| {
            r.read(|s| s.status_text.clone())
        })
        .register_get("time", |r: &mut ResponseApi| r.read(|s| s.time_ms as i64))
        .register_get("size", |r: &mut ResponseApi| {
            r.read(|s| s.size_bytes as i64)
        })
        .register_get("content_type", |r: &mut ResponseApi| {
            r.read(|s| s.content_type.clone())
        })
        .register_get("body", |r: &mut ResponseApi| r.read(|s| s.body.clone()))
        .register_fn("json", |r: &mut ResponseApi| {
            let body = r.read(|s| s.body.clone())?;
            json_to_dynamic(&body, "The response body")
        })
        .register_get("headers", |r: &mut ResponseApi| {
            r.read(|s| header_map(s.headers.iter().map(|(k, v)| (k, v))))
        })
        .register_fn("header", |r: &mut ResponseApi, name: &str| {
            r.read(|s| header_value(s.headers.iter().map(|(k, v)| (k, v)), name))
        });
}

// --------------------------------------------------------------- variables

#[derive(Clone, Copy, PartialEq, Eq)]
enum VarsKind {
    Environment,
    Collection,
    /// `vars`: reads like `{{name}}`, writes where the variable is defined.
    Resolved,
}

#[derive(Clone)]
struct VarsApi(Shared, VarsKind);

impl VarsApi {
    fn get(&self, name: &str) -> Option<String> {
        let state = self.0.borrow();
        let vars = &state.vars;
        let target = match self.1 {
            VarsKind::Environment => VarTarget::Environment,
            VarsKind::Collection => VarTarget::Collection,
            VarsKind::Resolved => match vars.defined_in(name) {
                Some(target) => target,
                // `.env` values and globals are read like `{{name}}`.
                None => {
                    return find(&vars.base, name).map(|v| v.effective_value().to_string());
                }
            },
        };
        vars.get(target, name).map(str::to_string)
    }

    /// Where a change to `name` goes: `env`/`collection` to their own list,
    /// `vars` to where it is defined, else the environment, else the
    /// collection (like "Set variable from response").
    fn target(&self, name: &str) -> Fallible<VarTarget> {
        let state = self.0.borrow();
        let vars = &state.vars;
        let target = match self.1 {
            VarsKind::Environment => VarTarget::Environment,
            VarsKind::Collection => VarTarget::Collection,
            VarsKind::Resolved => vars
                .defined_in(name)
                .unwrap_or(if vars.environment.is_some() {
                    VarTarget::Environment
                } else {
                    VarTarget::Collection
                }),
        };
        if vars.list(target).is_none() {
            return fail(match target {
                VarTarget::Environment => "No environment is active",
                VarTarget::Collection | VarTarget::Folder(_) => {
                    "The request isn't saved in a collection"
                }
            });
        }
        Ok(target)
    }

    fn change(&self, name: &str, value: Option<String>) -> Fallible<()> {
        let name = name.trim();
        if name.is_empty() {
            return fail("A variable needs a name");
        }
        if let Some(value) = &value {
            // Variable values are themselves resolved, so a value with {{ in
            // it (say, from a response) could pull other variables, secrets
            // included, into a later request. Same rule as captures.
            if value.contains("{{") {
                return fail(format!(
                    "Not setting {name}: the value contains {{{{, which would be read as a variable"
                ));
            }
        }
        let target = self.target(name)?;
        let mut state = self.0.borrow_mut();
        if let Some(list) = state.vars.list_mut(target) {
            set_in(list, name, value.as_deref());
        }
        state.changes.push(VarChange {
            target,
            name: name.to_string(),
            value,
        });
        Ok(())
    }
}

fn register_vars(engine: &mut Engine) {
    engine
        .register_type_with_name::<VarsApi>("Variables")
        .register_fn("get", |v: &mut VarsApi, name: &str| {
            v.get(name).map(Dynamic::from).unwrap_or(Dynamic::UNIT)
        })
        .register_fn("has", |v: &mut VarsApi, name: &str| v.get(name).is_some())
        .register_fn("set", |v: &mut VarsApi, name: &str, value: Dynamic| {
            let text = to_text(&value)?;
            // An empty current value falls back to the initial one.
            v.change(name, (!text.is_empty()).then_some(text))
        })
        .register_fn("unset", |v: &mut VarsApi, name: &str| v.change(name, None))
        .register_fn("resolve", |v: &mut VarsApi, text: &str| {
            let scope = v.0.borrow().vars.scope();
            crate::resolver::resolve_variables(text, Some(&scope))
                .or_else(|missing| fail(format!("Not defined: {}", missing.join(", "))))
        });
}

// ------------------------------------------------------------------- tests

fn record_test(state: &Shared, name: &str, error: Option<String>) {
    state.borrow_mut().report.tests.push(TestResult {
        name: name.to_string(),
        error,
    });
}

fn values_equal(ctx: &NativeCallContext, a: &Dynamic, b: &Dynamic) -> bool {
    ctx.call_native_fn::<bool>("==", (a.clone(), b.clone()))
        .unwrap_or(false)
}

/// A value as it would be written in a script: strings quoted.
fn shown(value: &Dynamic) -> String {
    if value.is_string() {
        format!("{:?}", value.to_string())
    } else if value.is_unit() {
        "()".to_string()
    } else {
        value.to_string()
    }
}

fn register_tests(engine: &mut Engine, state: &Shared) {
    let tests = state.clone();
    engine.register_fn(
        "test",
        move |ctx: NativeCallContext, name: &str, body: FnPtr| -> Fallible<()> {
            match body.call_within_context::<Dynamic>(&ctx, ()) {
                Ok(_) => record_test(&tests, name, None),
                Err(err) if is_fatal(&err) => return Err(err),
                Err(err) => record_test(&tests, name, Some(failure_message(&err))),
            }
            Ok(())
        },
    );
    let tests = state.clone();
    engine.register_fn("test", move |name: &str, passed: bool| {
        record_test(
            &tests,
            name,
            (!passed).then(|| "The condition was false".to_string()),
        );
    });
    engine
        .register_fn("assert", |passed: bool| -> Fallible<()> {
            if passed {
                Ok(())
            } else {
                fail("Assertion failed")
            }
        })
        .register_fn("assert", |passed: bool, message: &str| -> Fallible<()> {
            if passed {
                Ok(())
            } else {
                fail(message)
            }
        })
        .register_fn(
            "assert_eq",
            |ctx: NativeCallContext, actual: Dynamic, expected: Dynamic| -> Fallible<()> {
                if values_equal(&ctx, &actual, &expected) {
                    Ok(())
                } else {
                    fail(format!(
                        "Expected {}, got {}",
                        shown(&expected),
                        shown(&actual)
                    ))
                }
            },
        )
        .register_fn(
            "assert_ne",
            |ctx: NativeCallContext, actual: Dynamic, unexpected: Dynamic| -> Fallible<()> {
                if values_equal(&ctx, &actual, &unexpected) {
                    fail(format!(
                        "Expected something other than {}",
                        shown(&unexpected)
                    ))
                } else {
                    Ok(())
                }
            },
        );
}

// ----------------------------------------------------------------- helpers

fn register_helpers(engine: &mut Engine) {
    use crate::crypto::{hex, hmac_sha256, sha256};
    use base64::engine::general_purpose::STANDARD as b64;
    engine
        .register_fn("to_json", |value: Dynamic| -> Fallible<String> {
            let json: serde_json::Value = rhai::serde::from_dynamic(&value)?;
            Ok(json.to_string())
        })
        .register_fn("sha256", |text: &str| hex(&sha256(text.as_bytes())))
        .register_fn("hmac_sha256", |key: &str, text: &str| {
            hex(&hmac_sha256(key.as_bytes(), text.as_bytes()))
        })
        .register_fn("base64_encode", |text: &str| b64.encode(text))
        .register_fn("base64_decode", |text: &str| -> Fallible<String> {
            let bytes = b64
                .decode(text.trim())
                .map_err(|e| Box::<EvalAltResult>::from(format!("Not base64: {e}")))?;
            String::from_utf8(bytes).or_else(|_| fail("The decoded bytes aren't text"))
        })
        .register_fn("uuid", || {
            crate::resolver::dynamic_value("$guid").unwrap_or_default()
        })
        .register_fn("unix_time", || unix_time().as_secs() as i64)
        .register_fn("unix_time_ms", || unix_time().as_millis() as i64);
}

fn unix_time() -> Duration {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::RequestScripts;

    fn request() -> RequestState {
        let mut request = RequestState::new(HttpMethod::GET);
        request.url = "https://api.test/items?page=1".into();
        request.params = vec![("page", "1").into()];
        request.headers = vec![("Accept", "application/json").into()];
        request
    }

    fn response(status: u16, body: &str) -> ResponseData {
        ResponseData {
            status,
            status_text: "OK".into(),
            body: body.into(),
            time_ms: 42,
            headers: vec![("x-request-id".to_string(), "abc".to_string())],
            ..ResponseData::default()
        }
    }

    fn vars() -> ScriptVars {
        ScriptVars {
            environment: Some(vec![EnvVariable::new("token", "env-token")]),
            collection: Some(vec![
                EnvVariable::new("base", "https://api.test"),
                EnvVariable::new("token", "collection-token"),
            ]),
            folders: Vec::new(),
            base: vec![EnvVariable::new("region", "eu")],
        }
    }

    fn pre(source: &str) -> ScriptRun {
        run_scripts(
            Phase::PreRequest,
            &[("Pre-request script".into(), source.into())],
            request(),
            None,
            vars(),
        )
    }

    #[test]
    fn a_graphql_body_reads_and_sets_as_query_and_variables() {
        let mut req = request();
        req.body.body_type = BodyType::GraphQL;
        req.body.graphql_query = "query { me { id } }".into();
        req.body.graphql_variables = r#"{"id": 1}"#.into();
        let run = run_scripts(
            Phase::PreRequest,
            &[(
                "Pre-request script".into(),
                r#"
                    let b = req.json();
                    assert_eq(b.query, "query { me { id } }");
                    assert_eq(b.variables.id, 1);
                    req.body = #{ query: "query { you }", variables: #{ id: 2 } };
                "#
                .into(),
            )],
            req,
            None,
            vars(),
        );
        assert!(!run.failed(), "{:?}", run.report.errors);
        assert_eq!(run.request.body.body_type, BodyType::GraphQL);
        assert_eq!(run.request.body.graphql_query, "query { you }");
        let vars: serde_json::Value =
            serde_json::from_str(&run.request.body.graphql_variables).unwrap();
        assert_eq!(vars, serde_json::json!({"id": 2}));
    }

    #[test]
    fn graphql_variables_scripts_cannot_read_are_kept() {
        let mut req = request();
        req.body.body_type = BodyType::GraphQL;
        req.body.graphql_query = "query($id: ID!) { user(id: $id) { name } }".into();
        req.body.graphql_variables = r#"{"id": {{userId}}}"#.into();
        let run = run_scripts(
            Phase::PreRequest,
            &[(
                "Pre-request script".into(),
                "let b = req.json(); b.query += \" \"; req.body = b;".into(),
            )],
            req,
            None,
            vars(),
        );
        assert!(!run.failed(), "{:?}", run.report.errors);
        assert_eq!(run.request.body.graphql_variables, r#"{"id": {{userId}}}"#);
    }

    fn post(source: &str, res: &ResponseData) -> ScriptRun {
        run_scripts(
            Phase::PostResponse,
            &[("Post-response script".into(), source.into())],
            request(),
            Some(res),
            vars(),
        )
    }

    #[test]
    fn set_param_with_ampersand_sends_one_param() {
        let run = pre(r#"req.set_param("q", "tom & jerry=1");"#);
        assert!(!run.failed(), "{:?}", run.report.errors);
        let (_, query) = crate::networking::url_and_query(&run.request, None).unwrap();
        assert_eq!(
            query,
            vec![
                ("page".to_string(), "1".to_string()),
                ("q".to_string(), "tom & jerry=1".to_string())
            ]
        );
    }

    #[test]
    fn print_output_is_capped() {
        let run = pre(r#"
            let s = "0123456789";
            let i = 0;
            while i < 14 { s += s; i += 1; }
            let n = 0;
            while n < 200 { print(s); n += 1; }
        "#);
        assert!(!run.failed(), "{:?}", run.report.errors);
        let logs = &run.report.logs;
        assert!(logs[0].len() < MAX_LOG_LINE + 64 && logs[0].ends_with("bytes, cut)"));
        let total: usize = logs.iter().map(|l| l.len()).sum();
        assert!(total <= MAX_LOG_BYTES + 256, "{total}");
        assert!(logs.last().unwrap().starts_with("(log output truncated"));

        let run = pre(r#"let n = 0; while n < 20000 { print("x"); n += 1; }"#);
        assert_eq!(run.report.logs.len(), MAX_LOG_LINES + 1);
    }

    fn with_body(body_type: BodyType) -> RequestState {
        let mut r = request();
        r.method = HttpMethod::POST;
        r.body.body_type = body_type;
        r.body.raw_content = "stale".into();
        r.body.url_encoded_fields = vec![("user", "x").into(), ("a b", "1&2").into()];
        r
    }

    fn pre_on(r: RequestState, source: &str) -> ScriptRun {
        run_scripts(
            Phase::PreRequest,
            &[("Pre-request script".into(), source.into())],
            r,
            None,
            vars(),
        )
    }

    #[test]
    fn form_body_reads_and_writes_its_fields() {
        let run = pre_on(
            with_body(BodyType::UrlEncoded),
            r#"print(req.body); req.body = "user=y&sig=a%2Bb";"#,
        );
        assert!(!run.failed(), "{:?}", run.report.errors);
        assert_eq!(run.report.logs, vec!["user=x&a+b=1%262"]);
        assert_eq!(run.request.body.body_type, BodyType::UrlEncoded);
        assert_eq!(
            run.request.body.url_encoded_fields,
            vec![("user", "y"), ("sig", "a+b")]
        );

        let run = pre_on(
            with_body(BodyType::UrlEncoded),
            r#"req.body = #{ user: "z", n: 2 };"#,
        );
        assert!(!run.failed(), "{:?}", run.report.errors);
        let mut fields = run.request.body.url_encoded_fields.clone();
        fields.sort_by(|a, b| a.key.cmp(&b.key));
        assert_eq!(fields, vec![("n", "2"), ("user", "z")]);
    }

    #[test]
    fn multipart_and_file_bodies_refuse_text() {
        for body_type in [BodyType::Multipart, BodyType::Binary] {
            let run = pre_on(with_body(body_type), r#"print(req.body); req.body = "x";"#);
            assert!(run.failed());
            assert_eq!(run.report.logs, vec![""]);
            assert!(run.report.errors[0].contains("req.body can't change"));
        }
    }

    #[test]
    fn pre_request_scripts_change_the_request() {
        let run = pre(r#"
            req.method = "post";
            req.url = "https://api.test/things?a=1&b=2";
            req.set_header("accept", "text/plain");
            req.set_header("X-Sig", sha256("abc"));
            req.set_param("b", 3);
            req.body = #{ name: "Velvet", tags: [1, 2] };
            print(req.header("Accept"));
        "#);
        assert!(!run.failed(), "{:?}", run.report.errors);
        let q = &run.request;
        assert_eq!(q.method, HttpMethod::POST);
        assert_eq!(q.url, "https://api.test/things?a=1&b=3");
        assert_eq!(q.params, vec![("a", "1"), ("b", "3")]);
        assert_eq!(q.headers[0], ("Accept", "text/plain"));
        assert_eq!(
            q.headers[1].value,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(q.body.body_type, BodyType::Raw);
        let body: serde_json::Value = serde_json::from_str(&q.body.raw_content).unwrap();
        assert_eq!(body, serde_json::json!({"name": "Velvet", "tags": [1, 2]}));
        assert_eq!(q.headers[2], ("Content-Type", "application/json"));
        assert_eq!(run.report.logs, vec!["text/plain"]);
    }

    #[test]
    fn a_json_body_from_a_script_keeps_a_content_type_already_set() {
        let run = pre(r#"
            req.set_header("content-type", "application/vnd.api+json");
            req.body = [1, 2];
            req.body = "plain text";
        "#);
        assert!(!run.failed(), "{:?}", run.report.errors);
        let types: Vec<_> = on_rows(&run.request.headers)
            .filter(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .collect();
        assert_eq!(types.len(), 1);
        assert_eq!(types[0].1, "application/vnd.api+json");
    }

    #[test]
    fn variables_are_read_and_set_where_they_belong() {
        let run = pre(r#"
            assert_eq(vars.get("token"), "env-token");
            assert_eq(collection.get("token"), "collection-token");
            assert_eq(env.get("base"), ());
            assert_eq(vars.resolve("{{base}}/x"), "https://api.test/x");
            // Globals (and .env values) are read like {{name}}.
            assert_eq(vars.get("region"), "eu");
            assert_eq(vars.resolve("{{region}}"), "eu");
            env.set("session", 42);
            vars.set("base", "https://staging.test");
            collection.unset("token");
            assert_eq(vars.get("session"), "42");
        "#);
        assert!(!run.failed(), "{:?}", run.report.errors);
        assert_eq!(
            run.changes,
            vec![
                VarChange {
                    target: VarTarget::Environment,
                    name: "session".into(),
                    value: Some("42".into())
                },
                VarChange {
                    target: VarTarget::Collection,
                    name: "base".into(),
                    value: Some("https://staging.test".into())
                },
                VarChange {
                    target: VarTarget::Collection,
                    name: "token".into(),
                    value: None
                },
            ]
        );
    }

    #[test]
    fn vars_reads_and_sets_the_nearest_folder_variable() {
        let vars = ScriptVars {
            environment: None,
            collection: Some(vec![EnvVariable::new("token", "collection")]),
            folders: vec![vec![EnvVariable::new("token", "")], Vec::new()],
            base: Vec::new(),
        };
        let run = run_scripts(
            Phase::PreRequest,
            &[(
                "Pre-request script".into(),
                r#"vars.set("token", "t-" + vars.get("token").len())"#.into(),
            )],
            request(),
            None,
            vars,
        );
        assert!(!run.failed(), "{:?}", run.report);
        assert_eq!(
            run.changes,
            vec![VarChange {
                target: VarTarget::Folder(0),
                name: "token".into(),
                value: Some("t-0".into()),
            }]
        );
        let mut app = AppData::default();
        let folder = |name: &str, items, variables| CollectionItem::Folder {
            name: name.into(),
            items,
            source_url: None,
            variables,
            auth: Default::default(),
            path: None,
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        };
        app.collections = vec![folder(
            "API",
            vec![folder(
                "Auth",
                Vec::new(),
                vec![EnvVariable::new("token", "")],
            )],
            Vec::new(),
        )];
        apply_changes(&mut app, Some(&[0, 0]), &run.changes);
        assert_eq!(
            variables_of(&app, &VarSource::Collection(vec![0, 0])).unwrap()[0].current_value,
            "t-0"
        );
    }

    #[test]
    fn values_that_would_read_as_variables_are_refused() {
        let run = pre(r#"env.set("x", "{{secret}}")"#);
        assert!(run.failed());
        assert!(run.report.errors[0].contains("would be read as a variable"));
        assert!(run.changes.is_empty());
    }

    #[test]
    fn setting_without_an_environment_or_collection_fails() {
        let run = run_scripts(
            Phase::PreRequest,
            &[("Pre-request script".into(), r#"env.set("a", "1")"#.into())],
            request(),
            None,
            ScriptVars::default(),
        );
        assert!(run.report.errors[0].contains("No environment is active"));
        let run = run_scripts(
            Phase::PreRequest,
            &[("Pre-request script".into(), r#"vars.set("a", "1")"#.into())],
            request(),
            None,
            ScriptVars::default(),
        );
        assert!(run.report.errors[0].contains("isn't saved in a collection"));
    }

    #[test]
    fn post_response_scripts_run_tests() {
        let res = response(
            201,
            r#"{"data": {"id": 7, "name": "a"}, "items": [1, 2, 3]}"#,
        );
        let run = post(
            r#"
            let body = res.json();
            test("status is 201", res.status == 201);
            test("has an id", || assert(body.data.id == 7));
            test("three items", || assert_eq(body.items.len(), 4));
            test("name", || assert_eq(body.data.name, "b"));
            test("thrown", || throw "custom failure");
            test("header", || assert_eq(res.header("X-Request-ID"), "abc"));
            env.set("id", body.data.id);
            "#,
            &res,
        );
        assert!(!run.failed(), "{:?}", run.report.errors);
        let tests: Vec<_> = run
            .report
            .tests
            .iter()
            .map(|t| (t.name.as_str(), t.error.as_deref()))
            .collect();
        assert_eq!(
            tests,
            vec![
                ("status is 201", None),
                ("has an id", None),
                ("three items", Some("Expected 4, got 3")),
                ("name", Some(r#"Expected "b", got "a""#)),
                ("thrown", Some("custom failure")),
                ("header", None),
            ]
        );
        assert_eq!(run.changes[0].value.as_deref(), Some("7"));
    }

    #[test]
    fn the_request_is_read_only_after_sending() {
        let run = post(r#"req.url = "https://elsewhere""#, &response(200, ""));
        assert!(run.report.errors[0].contains("already sent"));
        assert_eq!(run.request.url, request().url);
    }

    #[test]
    fn res_is_only_there_after_the_response() {
        let run = pre("print(res.status)");
        assert!(run.failed());
        assert!(run.report.errors[0].starts_with("Pre-request script: "));
    }

    #[test]
    fn runaway_scripts_are_stopped() {
        let run = pre("loop { }");
        assert!(
            run.report.errors[0].contains("too many operations")
                || run.report.errors[0].contains("longer than"),
            "{:?}",
            run.report.errors
        );
        // Inside a test the limit still ends the script.
        let run = post(
            r#"test("spin", || { loop {} }); test("never", true);"#,
            &response(200, ""),
        );
        assert!(run.failed());
        assert!(run.report.tests.is_empty());
    }

    #[test]
    fn sandbox_symbols_are_unavailable() {
        assert!(pre(r#"eval("1")"#).failed());
        assert!(pre(r#"import "os" as os;"#).failed());
    }

    #[test]
    fn a_failing_script_stops_the_ones_after_it() {
        let run = run_scripts(
            Phase::PreRequest,
            &[
                (
                    "Collection pre-request script".to_string(),
                    "throw \"stop\"".to_string(),
                ),
                ("Pre-request script".into(), r#"env.set("a", "1")"#.into()),
            ],
            request(),
            None,
            vars(),
        );
        assert_eq!(
            run.report.errors,
            vec!["Collection pre-request script: Runtime error: stop (line 1, position 1)"]
        );
        assert!(run.changes.is_empty());
    }

    #[test]
    fn scripts_for_puts_the_collection_first_and_skips_empty_ones() {
        let mut saved = request();
        saved.scripts = RequestScripts {
            pre_request: "print(1)".into(),
            post_response: "  ".into(),
        };
        let app = AppData {
            collections: vec![CollectionItem::Folder {
                name: "Shop".into(),
                items: vec![],
                source_url: None,
                variables: vec![],
                auth: Default::default(),
                path: None,
                scripts: RequestScripts {
                    pre_request: "print(0)".into(),
                    post_response: "print(2)".into(),
                },
                headers: Vec::new(),
                description: String::new(),
            }],
            ..AppData::default()
        };
        assert_eq!(
            scripts_for(&app, Some(&[0]), &saved, Phase::PreRequest),
            vec![
                (
                    "Collection pre-request script".to_string(),
                    "print(0)".to_string()
                ),
                ("Pre-request script".to_string(), "print(1)".to_string()),
            ]
        );
        assert_eq!(
            scripts_for(&app, Some(&[0]), &saved, Phase::PostResponse),
            vec![(
                "Collection post-response script".to_string(),
                "print(2)".to_string()
            )]
        );
        assert_eq!(scripts_for(&app, None, &saved, Phase::PostResponse), vec![]);
    }

    #[test]
    fn apply_changes_sets_adds_and_unsets() {
        let mut env = Environment::new("dev");
        env.is_active = true;
        env.variables.push(EnvVariable::new("token", "initial"));
        env.variables.push(EnvVariable {
            current_value: "old".into(),
            secret: true,
            ..EnvVariable::new("added", "")
        });
        let mut app = AppData {
            environments: vec![env],
            ..AppData::default()
        };
        let change = |name: &str, value: Option<&str>| VarChange {
            target: VarTarget::Environment,
            name: name.into(),
            value: value.map(str::to_string),
        };
        apply_changes(
            &mut app,
            None,
            &[
                change("token", Some("t2")),
                change("new", Some("n")),
                change("added", None),
                VarChange {
                    target: VarTarget::Collection,
                    ..change("ignored", Some("x"))
                },
            ],
        );
        let vars = &app.environments[0].variables;
        let keys: Vec<_> = vars
            .iter()
            .map(|v| (v.key.as_str(), v.effective_value()))
            .collect();
        assert_eq!(keys, vec![("token", "t2"), ("added", ""), ("new", "n")]);
        assert_eq!(vars[0].initial_value, "initial");
        // Unsetting keeps the row, so a secret stays a secret.
        assert!(vars[1].secret);

        apply_changes(&mut app, None, &[change("token", None)]);
        assert_eq!(
            app.environments[0].variables[0].effective_value(),
            "initial"
        );
    }

    #[test]
    fn the_examples_in_the_docs_run() {
        let mut vars = vars();
        if let Some(env) = &mut vars.environment {
            env.push(EnvVariable::new("api_secret", "s3cret"));
        }
        let pre_example = r#"
            let now = unix_time();
            req.set_header("X-Timestamp", now);
            req.set_header("X-Signature", hmac_sha256(env.get("api_secret"), `${req.method} ${req.url} ${now}`));
        "#;
        let run = run_scripts(
            Phase::PreRequest,
            &[("Pre-request script".into(), pre_example.into())],
            request(),
            None,
            vars.clone(),
        );
        assert!(!run.failed(), "{:?}", run.report.errors);
        assert_eq!(run.request.headers.len(), 3);

        let post_example = r#"
            let body = res.json();
            test("status is 200", res.status == 200);
            test("returns a token", || assert(body.token != (), "no token in the body"));
            env.set("token", body.token);
        "#;
        let run = run_scripts(
            Phase::PostResponse,
            &[("Post-response script".into(), post_example.into())],
            request(),
            Some(&response(200, r#"{"token": "t"}"#)),
            vars,
        );
        assert!(!run.failed(), "{:?}", run.report.errors);
        assert!(run.report.tests.iter().all(|t| t.error.is_none()));
        assert_eq!(run.vars.get(VarTarget::Environment, "token"), Some("t"));
    }

    #[test]
    fn helpers_work() {
        let run = pre(r#"
            assert_eq(hmac_sha256("Jefe", "what do ya want for nothing?"),
                "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
            assert_eq(base64_decode(base64_encode("user:pass")), "user:pass");
            assert_eq(uuid().len(), 36);
            assert(unix_time() > 1700000000);
            assert_eq(parse_json(to_json(#{ a: 1 })).a, 1);
        "#);
        assert!(!run.failed(), "{:?}", run.report.errors);
    }
}
