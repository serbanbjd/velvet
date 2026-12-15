//! `velvet-cli`: record and replay API requests in Velvet's collections from
//! the command line. Built for LLM agents: every command takes `--json`, and
//! failures exit non-zero with the reason on stderr.

/// `println!` that ignores a closed stdout, so `velvet-cli list | head`
/// exits quietly instead of panicking on the broken pipe.
macro_rules! say {
    ($($arg:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}

// The app's engine (velvet-core), so the data format, the {{variable}}
// resolver and the request sender never drift from Velvet.
use velvet_core as engine;

mod request_spec;
mod store;
mod tree;

use anyhow::{anyhow, bail, Context, Result};
use clap::{Parser, Subcommand};
use engine::models::{
    ApiKeyLocation, AuthConfig, AuthType, CollectionItem, EnvVariable, Environment, KeyValue,
    RequestState, ResponseData,
};
use engine::pipeline::RunOutcome;
use engine::{collection_files, collections};
use request_spec::RequestArgs;
use serde_json::{json, Value};
use std::path::PathBuf;
use store::Store;

#[derive(Parser)]
#[command(
    name = "velvet-cli",
    version,
    about = "Record and re-run API requests in Velvet collections"
)]
struct Cli {
    /// Print machine-readable JSON instead of text
    #[arg(long, global = true)]
    json: bool,
    /// Data file to use instead of the Velvet app's own. One not named
    /// app_data.json keeps its workspaces in <name>.workspaces/ beside it, so
    /// a copy of app_data.json can be edited without touching the real data
    #[arg(long, global = true, env = "VELVET_DATA_FILE")]
    data_file: Option<PathBuf>,
    /// Workspace to use instead of the active one
    #[arg(long, global = true)]
    workspace: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print the path of the data file
    DataPath,
    /// Show the collection tree, or one folder of it
    List { path: Option<String> },
    /// Print a saved request as JSON (auth secrets masked unless --reveal)
    Show {
        path: String,
        /// Print the request's auth token, password, API key and client secret as saved
        #[arg(long)]
        reveal: bool,
    },
    /// Create a collection (a top-level folder), or keep one as a folder of files
    #[command(subcommand)]
    Collection(CollectionCommand),
    /// Create folders inside a collection
    #[command(subcommand)]
    Folder(FolderCommand),
    /// Save requests without sending them
    #[command(subcommand)]
    Request(RequestCommand),
    /// Remove a request, or a folder with --recursive
    Remove {
        path: String,
        #[arg(long)]
        recursive: bool,
    },
    /// Send a saved request
    Run {
        /// <Collection>/[Folder/...]/<Request>
        path: String,
        #[command(flatten)]
        send: SendOptions,
        /// Override a {name} path parameter for this run, as name=value
        #[arg(long = "path-param")]
        path_params: Vec<String>,
        /// Set or add a query parameter for this run, as key=value (repeatable)
        #[arg(short = 'q', long = "query")]
        query: Vec<String>,
    },
    /// Run every request of a collection or folder in order, like the
    /// app's runner; exits 2 if any request fails
    RunCollection {
        /// <Collection>[/Folder/...]
        path: String,
        #[command(flatten)]
        send: SendOptions,
        /// How many times to run the whole list
        #[arg(long, default_value_t = 1)]
        iterations: u32,
        /// Pause between requests, in milliseconds
        #[arg(long, default_value_t = 0, value_name = "MS")]
        delay: u64,
        /// Stop at the first failed request
        #[arg(long)]
        bail: bool,
        /// Also write the results as JUnit XML to this file
        #[arg(long, value_name = "FILE")]
        junit: Option<PathBuf>,
    },
    /// Send a request without saving it first; --save-as records it
    Send {
        #[command(flatten)]
        request: RequestArgs,
        #[command(flatten)]
        send: SendOptions,
        /// Save the request at <Collection>/[Folder/...]/<Request>
        #[arg(long)]
        save_as: Option<String>,
        /// Overwrite an existing request at --save-as
        #[arg(long)]
        force: bool,
    },
    /// Manage environments and their variables
    #[command(subcommand)]
    Env(EnvCommand),
    /// The workspace's global variables, which every request can use
    #[command(subcommand)]
    Globals(GlobalsCommand),
    /// Import an OpenAPI, Postman, Insomnia or Bruno file, folder or URL as a
    /// collection, or with --curl a curl command as one request
    Import {
        /// File path, Bruno collection folder or http(s) URL; with --curl,
        /// the curl command ("-" reads it from stdin)
        source: String,
        /// Name for the new collection (defaults to the one in the file);
        /// with --curl, where to save the request: <Collection>/[Folder/...]/<Request>
        #[arg(long)]
        name: Option<String>,
        /// SOURCE is a curl command, saved as one request at --name
        #[arg(long)]
        curl: bool,
        /// With --curl, overwrite an existing request at --name
        #[arg(long, requires = "curl")]
        force: bool,
    },
    /// Export a collection or folder as a Postman Collection v2.1 file
    Export {
        /// <Collection>[/Folder/...]
        path: String,
        /// Write to this file instead of printing it
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    /// Print a saved request as code to run elsewhere
    Code {
        /// <Collection>/[Folder/...]/<Request>
        path: String,
        /// curl, fetch, python or rust
        #[arg(long = "as", default_value = "curl", value_name = "LANGUAGE")]
        language: String,
        /// Environment to fill {{variables}} from (default: the active one)
        #[arg(long)]
        env: Option<String>,
        /// Extra variable, as key=value; wins over the environment
        #[arg(long = "var")]
        vars: Vec<String>,
        /// Fill in secret variables and auth secrets too (otherwise they show as ***)
        #[arg(long)]
        reveal: bool,
    },
}

#[derive(Subcommand)]
enum CollectionCommand {
    Create {
        name: String,
    },
    /// Print a collection's variables (secrets masked unless --reveal)
    Show {
        name: String,
        #[arg(long)]
        reveal: bool,
    },
    /// Set a collection variable; the active environment still wins on a clash
    Set {
        name: String,
        key: String,
        value: String,
        #[arg(long)]
        secret: bool,
        #[arg(long)]
        description: Option<String>,
    },
    Unset {
        name: String,
        key: String,
    },
    /// Set the auth that the collection's requests inherit
    Auth {
        name: String,
        #[command(flatten)]
        auth: AuthArgs,
    },
    /// Add the collection kept in a folder of YAML files (e.g. in a git repo)
    Open {
        dir: PathBuf,
    },
    /// Keep a collection as a folder of YAML files from now on; DIR must not exist or be empty
    Link {
        name: String,
        dir: PathBuf,
    },
    /// Keep a collection in Velvet's own data again; its folder stays on disk
    Unlink {
        name: String,
    },
}

#[derive(clap::Args)]
// One auth choice: a group, not the struct's own, so --api-key-in-query
// can go with --api-key. `build` checks that one was given.
#[group(skip)]
struct AuthArgs {
    /// Bearer token (use a {{variable}} and keep the secret in an environment)
    #[arg(long, group = "auth_choice")]
    bearer: Option<String>,
    /// Basic auth as user:password (may contain {{variables}})
    #[arg(long, group = "auth_choice")]
    basic: Option<String>,
    /// API key as name=value, sent as a header (may contain {{variables}})
    #[arg(long, group = "auth_choice", value_name = "NAME=VALUE")]
    api_key: Option<String>,
    /// Send the --api-key as a query parameter instead of a header
    #[arg(long, requires = "api_key")]
    api_key_in_query: bool,
    /// No auth
    #[arg(long, group = "auth_choice")]
    none: bool,
    /// Use the auth of the request's folders or collection (requests only)
    #[arg(long, group = "auth_choice")]
    inherit: bool,
}

impl AuthArgs {
    fn build(self) -> Result<AuthConfig> {
        let mut auth = AuthConfig::default();
        if let Some(token) = self.bearer {
            auth.auth_type = AuthType::Bearer;
            auth.bearer_token = token;
        } else if let Some(credentials) = self.basic {
            let (user, pass) = credentials
                .split_once(':')
                .ok_or_else(|| anyhow!("--basic must look like user:password"))?;
            auth.auth_type = AuthType::Basic;
            auth.basic_username = user.to_string();
            auth.basic_password = pass.to_string();
        } else if let Some(spec) = &self.api_key {
            auth = request_spec::api_key_auth(spec, self.api_key_in_query)?;
        } else if self.inherit {
            auth = AuthConfig::inherit();
        } else if !self.none {
            bail!("pick an auth: --bearer, --basic, --api-key, --none or --inherit");
        }
        Ok(auth)
    }
}

#[derive(Subcommand)]
enum FolderCommand {
    /// Create <Collection>/<Folder>/..., including missing parents
    Create { path: String },
}

// `Add` carries a whole request; commands are parsed once per run.
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
enum RequestCommand {
    /// Save a request at <Collection>/[Folder/...]/<Request>
    Add {
        path: String,
        #[command(flatten)]
        request: RequestArgs,
        /// Overwrite an existing request
        #[arg(long)]
        force: bool,
    },
    /// Change a saved request's auth; --inherit uses its collection's
    Auth {
        path: String,
        #[command(flatten)]
        auth: AuthArgs,
    },
}

#[derive(clap::Args)]
struct SendOptions {
    /// Environment to resolve {{variables}} with (default: the active one)
    #[arg(long)]
    env: Option<String>,
    /// Extra variable for this send only, as key=value; wins over the environment
    #[arg(long = "var")]
    vars: Vec<String>,
    /// Store the response with the saved request as an example (run and
    /// send only)
    #[arg(long)]
    save_response: bool,
    /// Exit with code 2 when the response status is 400 or above
    /// (run-collection always does)
    #[arg(long)]
    fail: bool,
    /// Seconds to wait for a connection or for more data before giving up;
    /// 0 waits forever (default: the app's Network setting, 30 seconds)
    #[arg(long, value_name = "SECONDS")]
    timeout: Option<u64>,
}

impl SendOptions {
    /// The app's network settings with this send's `--timeout`, if any.
    fn network(
        &self,
        settings: &engine::network::NetworkSettings,
    ) -> engine::network::NetworkSettings {
        let mut settings = settings.clone();
        if self.timeout.is_some() {
            settings.timeout_secs = self.timeout;
        }
        settings
    }
}

#[derive(Subcommand)]
enum GlobalsCommand {
    /// Print the global variables (secrets masked unless --reveal)
    Show {
        #[arg(long)]
        reveal: bool,
    },
    /// Set a global variable's value, creating it if needed
    Set {
        key: String,
        value: String,
        #[arg(long)]
        secret: bool,
        #[arg(long)]
        description: Option<String>,
    },
    Unset {
        key: String,
    },
}

#[derive(Subcommand)]
enum EnvCommand {
    List,
    /// Print an environment's variables (secrets masked unless --reveal)
    Show {
        name: String,
        #[arg(long)]
        reveal: bool,
    },
    Create {
        name: String,
    },
    /// Set a variable's initial value, creating the variable if needed
    Set {
        name: String,
        key: String,
        value: String,
        #[arg(long)]
        secret: bool,
        #[arg(long)]
        description: Option<String>,
    },
    Unset {
        name: String,
        key: String,
    },
    /// Make an environment the active one in the app
    Use {
        name: String,
    },
}

/// How many times a command restarts after the open app changed its data
/// under it. Commands that send a request never restart, so it isn't sent twice.
const CONFLICT_RETRIES: usize = 20;

/// Waits a little before retrying after a conflict, by a varying amount so
/// parallel commands stop colliding.
fn conflict_backoff(attempt: usize) {
    let jitter_ms = (std::process::id() as u64 * 7 + attempt as u64 * 13) % 40;
    std::thread::sleep(std::time::Duration::from_millis(
        10 * attempt as u64 + jitter_ms,
    ));
}

/// Saves what a `run` or `send` changed (history, a saved response or
/// request) after the request went out. A conflict with the open app retries
/// only this step, starting from the app's latest data, so the request is
/// never sent twice.
fn save_after_send(
    store: &mut Store,
    mut apply: impl FnMut(&mut Store) -> Result<()>,
) -> Result<()> {
    let mut attempt = 0;
    loop {
        store.refresh()?;
        match apply(store) {
            Err(err) if err.is::<store::Conflict>() && attempt < CONFLICT_RETRIES => {
                attempt += 1;
                conflict_backoff(attempt);
            }
            other => return other,
        }
    }
}

/// Prints the response even when saving afterwards failed, because the
/// request has already been sent. A failed save is reported on stderr and
/// makes the command exit 1, without suggesting to send it again.
fn finish_send(
    out: bool,
    method: &engine::models::HttpMethod,
    url: Option<&str>,
    outcome: &RunOutcome,
    fail: bool,
    saved: Result<()>,
) -> i32 {
    let code = print_response(out, method, url, outcome, fail);
    match saved {
        Ok(()) => code,
        Err(err) => {
            eprintln!(
                "warning: the request was sent, but saving it to Velvet failed: {:#}",
                err
            );
            1
        }
    }
}

fn main() {
    let json_output = Cli::parse().json;
    let mut attempt = 0;
    let result = loop {
        let cli = Cli::parse();
        let sends_request = matches!(
            cli.command,
            Command::Run { .. } | Command::Send { .. } | Command::RunCollection { .. }
        );
        match run(cli) {
            Err(err)
                if err.is::<store::Conflict>() && !sends_request && attempt < CONFLICT_RETRIES =>
            {
                attempt += 1;
                conflict_backoff(attempt);
            }
            other => break other,
        }
    };
    match result {
        Ok(code) => std::process::exit(code),
        Err(err) => {
            if json_output {
                say!("{}", json!({ "error": format!("{:#}", err) }));
            } else {
                eprintln!("error: {:#}", err);
            }
            std::process::exit(1);
        }
    }
}

/// Prints `value` as JSON, or `text` otherwise.
fn emit(json_output: bool, value: Value, text: impl FnOnce()) {
    if json_output {
        say!(
            "{}",
            serde_json::to_string_pretty(&value).unwrap_or_default()
        );
    } else {
        text();
    }
}

fn run(cli: Cli) -> Result<i32> {
    let mut store = Store::open(cli.data_file.clone())?;
    let out = cli.json;
    let ws_name = cli.workspace.clone();

    match cli.command {
        Command::DataPath => {
            let path = store.path.display().to_string();
            let live = store.is_live();
            emit(out, json!({ "path": path, "live": live }), || {
                say!("{}", path);
                if live {
                    say!("Velvet is open: changes go straight to the app");
                }
            });
        }
        Command::List { path } => {
            let ws = store.workspace(ws_name.as_deref())?;
            let items: &[CollectionItem] = match &path {
                None => ws.collections,
                Some(p) => {
                    let folder = collections::find_folder_by_name_path(ws.collections, p)
                        .ok_or_else(|| anyhow!("no folder at '{}'", p))?;
                    collections::folder_items(ws.collections, &folder).unwrap_or(&[])
                }
            };
            emit(out, tree::to_json(items), || {
                if items.is_empty() {
                    say!("(empty)");
                }
                tree::print(items, 0)
            });
        }
        Command::Show { path, reveal } => {
            let ws = store.workspace(ws_name.as_deref())?;
            let mut request = tree::get_request(ws.collections, &path)?.clone();
            if !reveal {
                request.auth = mask_auth(&request.auth);
            }
            say!("{}", serde_json::to_string_pretty(&request)?);
        }
        Command::Collection(CollectionCommand::Create { name }) => {
            create_folder(&mut store, ws_name.as_deref(), &name, out)?;
        }
        Command::Collection(CollectionCommand::Open { dir }) => {
            if store.is_live() {
                // The app keeps track of what each folder last held; it
                // must be the one to start syncing it.
                bail!("Velvet is open: use \"Open Collection Folder…\" in its sidebar instead");
            }
            let dir = std::path::absolute(&dir)?;
            let ws = store.workspace(ws_name.as_deref())?;
            if collection_files::linked_dirs(ws.collections).contains(&dir) {
                bail!("{} is already open", dir.display());
            }
            let collection = collection_files::open(&dir)
                .map_err(|e| anyhow!("could not open {}: {e}", dir.display()))?;
            let name = collections::item_name(&collection).to_string();
            if ws
                .collections
                .iter()
                .any(|c| collections::item_name(c) == name)
            {
                bail!(
                    "a collection named '{}' already exists; rename it or the one in {} first",
                    name,
                    dir.display()
                );
            }
            ws.collections.push(collection);
            collections::ensure_ids(ws.collections);
            store.save()?;
            emit(out, json!({ "collection": name, "path": dir }), || {
                say!("Opened {} from {}", name, dir.display())
            });
        }
        Command::Collection(CollectionCommand::Link { name, dir }) => {
            if store.is_live() {
                // The app keeps track of what each folder last held; it
                // must be the one to start syncing it.
                bail!("Velvet is open: use \"Save as Folder…\" in its sidebar instead");
            }
            let dir = std::path::absolute(&dir)?;
            let ws = store.workspace(ws_name.as_deref())?;
            let path = tree::collection_path_mut(ws.collections, &name)?;
            if let Some(current) = path {
                bail!("'{}' is already kept in {}", name, current);
            }
            collection_files::link(&dir, &name)?;
            *path = Some(dir.to_string_lossy().into_owned());
            store.save()?;
            emit(out, json!({ "collection": name, "path": dir }), || {
                say!("{} is now kept in {}", name, dir.display())
            });
        }
        Command::Collection(CollectionCommand::Unlink { name }) => {
            if store.is_live() {
                // Only the app knows whether it could read the folder.
                bail!("Velvet is open: use \"Stop Syncing Folder\" in its sidebar instead");
            }
            let ws = store.workspace(ws_name.as_deref())?;
            let path = tree::collection_path_mut(ws.collections, &name)?;
            let Some(current) = path.clone() else {
                bail!("'{}' isn't kept in a folder", name);
            };
            if collection_files::is_placeholder(std::path::Path::new(&current)) {
                bail!(
                    "{} couldn't be read, so Velvet has none of '{}' to keep; fix or restore the folder first",
                    current,
                    name
                );
            }
            let dir = path.take().unwrap_or_default();
            store.save()?;
            emit(out, json!({ "collection": name, "path": dir }), || {
                say!(
                    "{} is kept in Velvet's data again; {} is left as it is",
                    name,
                    dir
                )
            });
        }
        Command::Collection(CollectionCommand::Show { name, reveal }) => {
            let ws = store.workspace(ws_name.as_deref())?;
            let auth = describe_auth(tree::collection_auth_mut(ws.collections, &name)?, reveal);
            if !out {
                say!("auth: {}", auth);
            }
            let vars = tree::collection_variables_mut(ws.collections, &name)?;
            print_variables(
                out,
                json!({ "collection": name, "auth": auth }),
                vars,
                reveal,
            );
        }
        Command::Collection(CollectionCommand::Auth { name, auth }) => {
            if auth.inherit {
                bail!(
                    "a collection has nothing to inherit from; use --bearer, --basic, --api-key or --none"
                );
            }
            let auth = auth.build()?;
            let ws = store.workspace(ws_name.as_deref())?;
            *tree::collection_auth_mut(ws.collections, &name)? = auth.clone();
            store.save()?;
            let described = describe_auth(&auth, false);
            emit(
                out,
                json!({ "collection": name, "auth": described }),
                || say!("{} auth: {}", name, described),
            );
        }
        Command::Collection(CollectionCommand::Set {
            name,
            key,
            value,
            secret,
            description,
        }) => {
            let ws = store.workspace(ws_name.as_deref())?;
            set_variable(
                tree::collection_variables_mut(ws.collections, &name)?,
                &key,
                value,
                secret,
                description,
            );
            store.save()?;
            emit(out, json!({ "collection": name, "set": key }), || {
                say!("Set {} in {}", key, name)
            });
        }
        Command::Collection(CollectionCommand::Unset { name, key }) => {
            let ws = store.workspace(ws_name.as_deref())?;
            let vars = tree::collection_variables_mut(ws.collections, &name)?;
            let before = vars.len();
            vars.retain(|v| v.key != key);
            if vars.len() == before {
                bail!("'{}' has no variable '{}'", name, key);
            }
            store.save()?;
            emit(out, json!({ "collection": name, "unset": key }), || {
                say!("Removed {} from {}", key, name)
            });
        }
        Command::Folder(FolderCommand::Create { path }) => {
            create_folder(&mut store, ws_name.as_deref(), &path, out)?;
        }
        Command::Request(RequestCommand::Add {
            path,
            request,
            force,
        }) => {
            let (_, name) = tree::split_request_path(&path)?;
            let request = request.build(&name)?;
            let ws = store.workspace(ws_name.as_deref())?;
            let replaced = save_request(ws.collections, &path, request, force)?;
            store.save()?;
            let verb = if replaced { "Updated" } else { "Saved" };
            emit(out, json!({ "saved": path, "replaced": replaced }), || {
                say!("{} {}", verb, path)
            });
        }
        Command::Request(RequestCommand::Auth { path, auth }) => {
            let auth = auth.build()?;
            let ws = store.workspace(ws_name.as_deref())?;
            tree::get_request_mut(ws.collections, &path)?.auth = auth.clone();
            store.save()?;
            let described = describe_auth(&auth, false);
            emit(out, json!({ "request": path, "auth": described }), || {
                say!("{} auth: {}", path, described)
            });
        }
        Command::Remove { path, recursive } => {
            let ws = store.workspace(ws_name.as_deref())?;
            let index_path = tree::find_item(ws.collections, &path)?;
            if let Some(CollectionItem::Folder { items, .. }) =
                collections::item_at(ws.collections, &index_path)
            {
                if !items.is_empty() && !recursive {
                    bail!(
                        "'{}' is a folder with {} item(s); pass --recursive to remove it",
                        path,
                        items.len()
                    );
                }
            }
            collections::remove_item(ws.collections, &index_path);
            store.save()?;
            emit(out, json!({ "removed": path }), || say!("Removed {}", path));
        }
        Command::Run {
            path,
            send,
            path_params,
            query,
        } => {
            let ws = store.workspace(ws_name.as_deref())?;
            let mut request = tree::get_request(ws.collections, &path)?.clone();
            for p in &path_params {
                let (k, v) = p
                    .split_once('=')
                    .ok_or_else(|| anyhow!("--path-param '{}' must look like name=value", p))?;
                match request.path_params.iter_mut().find(|(name, _)| name == k) {
                    Some(entry) => entry.1 = v.to_string(),
                    None => bail!("'{}' has no {{{}}} path parameter", path, k),
                }
            }
            for q in &query {
                let (k, v) = q
                    .split_once('=')
                    .ok_or_else(|| anyhow!("--query '{}' must look like key=value", q))?;
                // Giving a param on the command line also turns it on. An
                // enabled row with the key is the one to change.
                let row = request
                    .params
                    .iter()
                    .position(|row| row.enabled && row.key == k)
                    .or_else(|| request.params.iter().position(|row| row.key == k));
                match row.map(|i| &mut request.params[i]) {
                    Some(row) => {
                        row.value = v.to_string();
                        row.enabled = true;
                    }
                    None => request.params.push(KeyValue::new(k, v)),
                }
            }
            let (outcome, edits) = execute(&mut store, ws_name.as_deref(), &request, None, &send)?;
            // What went out, after the pre-request scripts.
            let url = final_url(&outcome.sent, outcome.scope.as_ref());
            let response = outcome.response.clone();
            let saved = save_after_send(&mut store, |store| {
                apply_edits(store, ws_name.as_deref(), &edits)?;
                record(
                    store,
                    ws_name.as_deref(),
                    &request,
                    &response,
                    send.save_response.then_some(path.as_str()),
                )
            });
            return Ok(finish_send(
                out,
                &outcome.sent.method,
                url.as_deref(),
                &outcome,
                send.fail,
                saved,
            ));
        }
        Command::Send {
            request,
            send,
            save_as,
            force,
        } => {
            let name = match &save_as {
                Some(p) => tree::split_request_path(p)?.1,
                None => "Untitled Request".to_string(),
            };
            let request = request.build(&name)?;
            let ws = store.workspace(ws_name.as_deref())?;
            if let Some(p) = &save_as {
                if !force && tree::find_request(ws.collections, p)?.is_some() {
                    bail!(
                        "a request already exists at '{}'; pass --force to overwrite it",
                        p
                    );
                }
            }
            let (outcome, edits) = execute(
                &mut store,
                ws_name.as_deref(),
                &request,
                save_as.as_deref(),
                &send,
            )?;
            let url = final_url(&outcome.sent, outcome.scope.as_ref());
            let response = outcome.response.clone();
            let response_target = if send.save_response {
                save_as.as_deref()
            } else {
                None
            };
            let saved = save_after_send(&mut store, |store| {
                // Saved first: a capture may go into the collection it creates.
                if let Some(p) = &save_as {
                    let ws = store.workspace(ws_name.as_deref())?;
                    save_request(ws.collections, p, request.clone(), true)?;
                }
                apply_edits(store, ws_name.as_deref(), &edits)?;
                record(
                    store,
                    ws_name.as_deref(),
                    &request,
                    &response,
                    response_target,
                )
            });
            if saved.is_ok() {
                if let Some(p) = &save_as {
                    if !out {
                        eprintln!("Saved {}", p);
                    }
                }
            }
            return Ok(finish_send(
                out,
                &outcome.sent.method,
                url.as_deref(),
                &outcome,
                send.fail,
                saved,
            ));
        }
        Command::RunCollection {
            path,
            send,
            iterations,
            delay,
            bail,
            junit,
        } => {
            if send.save_response {
                bail!("--save-response works with run and send, not run-collection");
            }
            let ws = store.workspace(ws_name.as_deref())?;
            let folder = collections::find_folder_by_name_path(ws.collections, &path)
                .ok_or_else(|| anyhow!("no collection or folder at '{}'", path))?;
            let items = engine::runner::requests_at(ws.collections, &folder);
            if items.is_empty() {
                bail!("'{}' has no requests", path);
            }
            let (data, before, clients) =
                prepare_run(&mut store, ws_name.as_deref(), &send, |_| Ok(()))?;
            let options = engine::runner::RunnerOptions {
                iterations,
                delay_ms: delay,
                stop_on_failure: bail,
            };
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let many = iterations > 1;
            let steps = runtime.block_on(engine::runner::run_collection(
                &data,
                &clients,
                &items,
                &options,
                |step| {
                    if out {
                        return;
                    }
                    let res = &step.outcome.response;
                    let mark = if step.passed() { "✓" } else { "✗" };
                    let status = if res.status == 0 {
                        "error".to_string()
                    } else {
                        res.status.to_string()
                    };
                    let round = if many {
                        format!("[{}] ", step.iteration)
                    } else {
                        String::new()
                    };
                    let tests = &step.outcome.report.tests;
                    let tests = if tests.is_empty() {
                        String::new()
                    } else {
                        let ok = tests.iter().filter(|t| t.error.is_none()).count();
                        format!("  tests {ok}/{}", tests.len())
                    };
                    say!(
                        "{mark} {round}{:<6} {}  {status}  {} ms{tests}",
                        step.method.as_str(),
                        step.path,
                        res.time_ms
                    );
                    if !step.passed() {
                        say!("    {}", step.failure());
                    }
                },
            ));
            let edits = before.edits(&data.borrow(), Some(&folder), true);
            let saved = save_after_send(&mut store, |store| {
                apply_edits(store, ws_name.as_deref(), &edits)?;
                if edits.is_empty() {
                    Ok(())
                } else {
                    store.save()
                }
            });
            // Written before the report, but a failure is told after it:
            // the requests were sent, so their results are still shown.
            let junit_written = junit.as_ref().map(|file| {
                std::fs::write(file, engine::runner::junit_xml(&path, &steps))
                    .with_context(|| format!("could not write {}", file.display()))
            });
            let failed = steps.iter().filter(|s| !s.passed()).count();
            let total_ms: u64 = steps.iter().map(|s| s.outcome.response.time_ms).sum();
            emit(
                out,
                json!({
                    "path": path,
                    "passed": steps.len() - failed,
                    "failed": failed,
                    "time_ms": total_ms,
                    "steps": steps.iter().map(|s| json!({
                        "iteration": s.iteration,
                        "path": s.path,
                        "method": s.method.as_str(),
                        "status": s.outcome.response.status,
                        "time_ms": s.outcome.response.time_ms,
                        "passed": s.passed(),
                        "failure": (!s.passed()).then(|| s.failure()),
                        "tests": s.outcome.report.tests.iter().map(|t| json!({ "name": t.name, "passed": t.error.is_none(), "error": t.error })).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>(),
                }),
                || {
                    say!(
                        "\n{} passed, {} failed, {} ms",
                        steps.len() - failed,
                        failed,
                        total_ms
                    )
                },
            );
            let mut code = if failed > 0 { 2 } else { 0 };
            if let Err(err) = saved {
                eprintln!("warning: the run finished, but saving variables failed: {err:#}");
                code = 1;
            }
            if let Some(Err(err)) = junit_written {
                eprintln!("warning: the run finished, but {err:#}");
                code = 1;
            }
            return Ok(code);
        }
        Command::Env(cmd) => env_command(&mut store, ws_name.as_deref(), cmd, out)?,
        Command::Globals(cmd) => globals_command(&mut store, ws_name.as_deref(), cmd, out)?,
        Command::Import {
            source,
            name,
            curl: true,
            force,
        } => {
            let command = if source == "-" {
                let mut text = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut text)?;
                text
            } else {
                source
            };
            let path = name.ok_or_else(|| {
                anyhow!("--curl needs --name <Collection>/[Folder/...]/<Request> to save it at")
            })?;
            let (_, request_name) = tree::split_request_path(&path)?;
            let mut request = engine::curl::parse_curl(&command)
                .map_err(|e| anyhow!("could not read the curl command: {e}"))?;
            request.name = request_name;
            request.path_params =
                engine::models::sync_path_params(&request.url, &request.path_params);
            let ws = store.workspace(ws_name.as_deref())?;
            let replaced = save_request(ws.collections, &path, request.clone(), force)?;
            store.save()?;
            emit(
                out,
                json!({ "saved": path, "replaced": replaced, "method": request.method.as_str(), "url": request.url }),
                || {
                    say!(
                        "Saved {} {} as {}",
                        request.method.as_str(),
                        request.url,
                        path
                    )
                },
            );
        }
        Command::Export { path, output } => {
            let ws = store.workspace(ws_name.as_deref())?;
            let folder = collections::find_folder_by_name_path(ws.collections, &path)
                .ok_or_else(|| anyhow!("no collection or folder at '{}'", path))?;
            let json = engine::postman_export::export_postman(ws.collections, &folder)
                .ok_or_else(|| anyhow!("no collection or folder at '{}'", path))?;
            match output {
                Some(file) => {
                    std::fs::write(&file, &json)
                        .with_context(|| format!("writing {}", file.display()))?;
                    emit(out, json!({ "path": file.display().to_string() }), || {
                        say!("Exported '{}' to {}", path, file.display())
                    });
                }
                None => println!("{json}"),
            }
        }
        Command::Code {
            path,
            language,
            env,
            vars,
            reveal,
        } => {
            let lang = engine::snippet::SnippetLanguage::from_id(&language).ok_or_else(|| {
                anyhow!("--as must be one of: curl, fetch, python, rust (got '{language}')")
            })?;
            let ws = store.workspace(ws_name.as_deref())?;
            let mut request = tree::get_request(ws.collections, &path)?.clone();
            request.headers = engine::variables::with_inherited_headers(
                tree::inherited_headers_for(ws.collections, &path),
                request.headers,
            );
            let collection_vars = tree::collection_variables_for(ws.collections, ws.globals, &path);
            let options = SendOptions {
                env,
                vars,
                save_response: false,
                fail: false,
                timeout: None,
            };
            let scope = pick_environment(ws.environments, &collection_vars, &options)?;
            // Like every other output, secrets are masked unless asked for.
            let scope = if reveal {
                scope
            } else {
                scope.as_ref().map(mask_secrets)
            };
            let auth = tree::effective_auth(ws.collections, Some(&path), &request.auth);
            let auth = if reveal { auth } else { mask_auth(&auth) };
            let code = engine::snippet::snippet(&request, &auth, scope.as_ref(), lang);
            emit(out, json!({ "language": lang.id(), "code": code }), || {
                say!("{}", code.trim_end())
            });
        }
        Command::Import {
            source,
            name,
            curl: false,
            ..
        } => {
            let dir = std::path::Path::new(&source);
            let (mut collection, environments) = if dir.is_dir() {
                engine::bru::parse_bruno_dir(dir).map_err(|e| anyhow!(e))?
            } else {
                let (content, source_url) = read_source(&source)?;
                parse_import(&content, source_url)?
            };
            store.refresh()?;
            if let (Some(new_name), CollectionItem::Folder { name, .. }) = (&name, &mut collection)
            {
                *name = new_name.clone();
            }
            let collection_name = collections::item_name(&collection).to_string();
            let count = count_requests(std::slice::from_ref(&collection));
            let ws = store.workspace(ws_name.as_deref())?;
            if ws
                .collections
                .iter()
                .any(|c| collections::item_name(c) == collection_name)
            {
                bail!(
                    "a collection named '{}' already exists; pass --name to pick another",
                    collection_name
                );
            }
            collections::add_collection(ws.collections, collection);
            let env_names: Vec<String> = environments.iter().map(|e| e.name.clone()).collect();
            ws.environments.extend(environments);
            store.save()?;
            emit(
                out,
                json!({ "collection": collection_name, "requests": count, "environments": env_names }),
                || say!("Imported '{}' with {} request(s)", collection_name, count),
            );
        }
    }
    Ok(0)
}

fn create_folder(store: &mut Store, ws_name: Option<&str>, path: &str, out: bool) -> Result<()> {
    let folders = tree::segments(path);
    if folders.is_empty() {
        bail!("empty folder path");
    }
    let ws = store.workspace(ws_name)?;
    let (_, created) = tree::ensure_folder(ws.collections, &folders)?;
    if created {
        store.save()?;
    }
    let path = folders.join("/");
    emit(out, json!({ "folder": path, "created": created }), || {
        say!(
            "{} {}",
            if created {
                "Created"
            } else {
                "Already exists:"
            },
            path
        )
    });
    Ok(())
}

/// Saves `request` at `path`, creating missing folders. Returns whether an
/// existing request was replaced.
fn save_request(
    items: &mut Vec<CollectionItem>,
    path: &str,
    request: RequestState,
    force: bool,
) -> Result<bool> {
    if let Some(existing) = tree::find_request(items, path)? {
        if !force {
            bail!(
                "a request already exists at '{}'; pass --force to overwrite it",
                path
            );
        }
        collections::replace_request(items, &existing, request);
        return Ok(true);
    }
    let (folders, name) = tree::split_request_path(path)?;
    let (folder_path, _) = tree::ensure_folder(items, &folders)?;
    collections::append_to_folder(items, &folder_path, CollectionItem::Request(name, request))
        .ok_or_else(|| anyhow!("could not save '{}'", path))?;
    Ok(false)
}

/// The variable set a send resolves with, layered like the app's
/// `variables::request_scope`: collection variables, then the environment
/// (`--env` or the active one), then `--var` overrides. `value_of` takes the
/// last match, so later layers win.
fn pick_environment(
    environments: &[Environment],
    collection_vars: &[EnvVariable],
    send: &SendOptions,
) -> Result<Option<Environment>> {
    let chosen = match &send.env {
        Some(name) => Some(
            environments
                .iter()
                .find(|e| e.name == *name)
                .ok_or_else(|| anyhow!("no environment named '{}'", name))?,
        ),
        None => environments.iter().find(|e| e.is_active),
    };
    if chosen.is_none() && collection_vars.is_empty() && send.vars.is_empty() {
        return Ok(None);
    }
    let mut env = Environment::new(
        chosen
            .map(|e| e.name.clone())
            .unwrap_or_else(|| "velvet-cli".to_string()),
    );
    env.is_active = true;
    env.variables.extend(collection_vars.iter().cloned());
    if let Some(chosen) = chosen {
        env.variables.extend(chosen.variables.iter().cloned());
    }
    {
        for var in &send.vars {
            let (k, v) = var
                .split_once('=')
                .ok_or_else(|| anyhow!("--var '{}' must look like key=value", var))?;
            env.variables.push(EnvVariable::new(k.trim(), v));
        }
    }
    Ok(Some(env))
}

/// Sets a variable's initial value, adding the variable if it is new.
fn set_variable(
    vars: &mut Vec<EnvVariable>,
    key: &str,
    value: String,
    secret: bool,
    description: Option<String>,
) {
    let index = match vars.iter().position(|v| v.key == key) {
        Some(i) => i,
        None => {
            vars.push(EnvVariable::new(key, ""));
            vars.len() - 1
        }
    };
    let var = &mut vars[index];
    var.initial_value = value;
    // A stale local override would otherwise shadow the new value.
    var.current_value.clear();
    var.secret |= secret;
    if let Some(d) = description {
        var.description = d;
    }
}

/// Prints variables, merging them into `header` as `"variables"` for JSON.
fn print_variables(out: bool, mut header: Value, vars: &[EnvVariable], reveal: bool) {
    let masked = |v: &EnvVariable| {
        if v.secret && !reveal {
            "••••••".to_string()
        } else {
            v.effective_value().to_string()
        }
    };
    header["variables"] = vars
        .iter()
        .map(|v| {
            json!({
                "key": v.key,
                "value": masked(v),
                "enabled": v.enabled,
                "secret": v.secret,
                "description": v.description,
            })
        })
        .collect();
    emit(out, header, || {
        if vars.is_empty() {
            say!("(no variables)");
        }
        for v in vars {
            let off = if v.enabled { "" } else { "  (disabled)" };
            say!("{} = {}{}", v.key, masked(v), off);
        }
    });
}

/// Runs `request` the way the app does (see `engine::pipeline`): inherited
/// auth, collection and environment variables, scripts and captures. Works
/// on a copy of the workspace; returns what the captures and scripts
/// changed, for [`apply_edits`] once the data is saved. `save_as` places a
/// request that isn't saved yet, so it sees that collection's variables.
/// The name of the environment `execute` makes up to hold --var values.
const CLI_ENV: &str = "velvet-cli";

fn execute(
    store: &mut Store,
    ws_name: Option<&str>,
    request: &RequestState,
    save_as: Option<&str>,
    send: &SendOptions,
) -> Result<(RunOutcome, Vec<engine::pipeline::VarEdit>)> {
    let mut request = request.clone();
    if request.id.is_empty() && save_as.is_some() {
        request.id = collections::new_id();
    }
    let (data, before, clients) = prepare_run(store, ws_name, send, |copy| {
        if let Some(path) = save_as {
            save_request(&mut copy.collections, path, request.clone(), true)?;
        }
        Ok(())
    })?;
    // Replacing a saved request keeps its id: run as that request.
    if let Some(path) = save_as {
        let data = data.borrow();
        if let Some(at) = tree::find_request(&data.collections, path)? {
            if let Some(engine::models::CollectionItem::Request(_, saved)) =
                collections::item_at(&data.collections, &at)
            {
                request.id = saved.id.clone();
            }
        }
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let saved_id = (!request.id.is_empty()).then(|| request.id.clone());
    let outcome = runtime.block_on(engine::pipeline::run_request(
        &data,
        &clients,
        request,
        saved_id.as_deref(),
        false,
    ));
    let after = data.into_inner();
    let at = engine::variables::folder_path_for(&after, saved_id.as_deref());
    let edits = before.edits(&after, at.as_deref(), false);
    Ok((outcome, edits))
}

/// The first folder under the folder at `at` (depth first) that defines
/// the variable `key`.
fn folder_defining(
    items: &[engine::models::CollectionItem],
    at: &[usize],
    key: &str,
) -> Option<Vec<usize>> {
    let engine::models::CollectionItem::Folder {
        items: children, ..
    } = collections::item_at(items, at)?
    else {
        return None;
    };
    children.iter().enumerate().find_map(|(i, child)| {
        let engine::models::CollectionItem::Folder { variables, .. } = child else {
            return None;
        };
        let mut path = at.to_vec();
        path.push(i);
        if variables.iter().any(|v| v.enabled && v.key == key) {
            Some(path)
        } else {
            folder_defining(items, &path, key)
        }
    })
}

/// The workspace copy as it was before a run, to tell what the run changed.
struct RunBase {
    data: engine::models::AppData,
    /// Whether `prepare_run` made up an active environment for --var.
    made_up_env: bool,
}

impl RunBase {
    /// What captures and scripts changed, for [`apply_edits`]. A --var value
    /// is never saved unless a capture or script set it. The environment
    /// made up for --var is never saved either: what was stored in it goes
    /// where it would have gone without --var, for a request in the folder
    /// at `at` (an index path): the nearest folder defining the variable,
    /// else the collection.
    ///
    /// With `below` (a collection run, where `at` is the folder run), a
    /// folder under `at` defining the variable counts too, since the
    /// requests that ran are in it.
    fn edits(
        &self,
        after: &engine::models::AppData,
        at: Option<&[usize]>,
        below: bool,
    ) -> Vec<engine::pipeline::VarEdit> {
        use engine::pipeline::VarOwner;
        let mut edits = engine::pipeline::variable_edits(&self.data, after);
        if !self.made_up_env {
            return edits;
        }
        let mut without = after.clone();
        without
            .environments
            .retain(|e| !(e.is_active && e.name == CLI_ENV));
        let made_up = VarOwner::Environment(CLI_ENV.to_string());
        edits.retain_mut(|edit| {
            if edit.owner != made_up {
                return true;
            }
            let found = match engine::variables::lookup(&without, at, &edit.key).map(|v| v.source) {
                Some(engine::variables::VarSource::Collection(path)) => Some(path),
                _ => None,
            };
            let folder = found
                .or_else(|| {
                    let at = at.filter(|_| below)?;
                    folder_defining(&after.collections, at, &edit.key)
                })
                .or_else(|| at.and_then(|at| at.first()).map(|&i| vec![i]));
            match folder
                .as_deref()
                .and_then(|at| engine::pipeline::folder_owner(&after.collections, at))
            {
                Some((owner, nth)) => {
                    edit.owner = owner;
                    edit.owner_nth = nth;
                    true
                }
                None => false,
            }
        });
        edits
    }
}

/// A copy of the workspace to run requests on, set up for `send`'s `--env`
/// and `--var`, a snapshot of it for `variable_edits`, and the clients.
/// `adjust` can change the copy first (e.g. place an unsaved request).
fn prepare_run(
    store: &mut Store,
    ws_name: Option<&str>,
    send: &SendOptions,
    adjust: impl FnOnce(&mut engine::models::AppData) -> Result<()>,
) -> Result<(
    std::cell::RefCell<engine::models::AppData>,
    RunBase,
    engine::network::Clients,
)> {
    let network = send.network(&store.data.network);
    let ws = store.workspace(ws_name)?;
    let mut copy = engine::models::AppData {
        collections: ws.collections.clone(),
        environments: ws.environments.clone(),
        globals: ws.globals.clone(),
        ..Default::default()
    };
    adjust(&mut copy)?;
    if let Some(name) = &send.env {
        if !copy.environments.iter().any(|e| e.name == *name) {
            bail!("no environment named '{}'", name);
        }
        for env in &mut copy.environments {
            env.is_active = env.name == *name;
        }
    }
    // --var values go into the active environment, or into one made up for
    // this run. That one is never saved: what captures and scripts store in
    // it goes where they would have stored it without --var (see
    // [`RunBase::edits`]).
    let mut made_up_env = false;
    if !send.vars.is_empty() {
        if !copy.environments.iter().any(|e| e.is_active) {
            let mut env = Environment::new(CLI_ENV);
            env.is_active = true;
            copy.environments.push(env);
            made_up_env = true;
        }
        let active = copy
            .environments
            .iter_mut()
            .find(|e| e.is_active)
            .expect("an active environment was just ensured");
        for var in &send.vars {
            let (k, v) = var
                .split_once('=')
                .ok_or_else(|| anyhow!("--var '{}' must look like key=value", var))?;
            // Set in place when the environment has it, so a capture into
            // it is saved onto that variable rather than as a new one.
            let key = k.trim();
            match active
                .variables
                .iter_mut()
                .rev()
                .find(|var| var.enabled && var.key == key)
            {
                // Both values, so an empty --var isn't read as "use the
                // initial value". Only current values are ever saved.
                Some(existing) => {
                    existing.initial_value = v.to_string();
                    existing.current_value = v.to_string();
                }
                None => active.variables.push(EnvVariable::new(key, v)),
            }
        }
    }
    // Same proxy and certificates as the app. The CLI keeps no cookies.
    let clients = engine::network::Clients::build(&network, None)
        .map_err(|e| anyhow!("network settings: {e}"))?;
    let before = RunBase {
        data: copy.clone(),
        made_up_env,
    };
    Ok((std::cell::RefCell::new(copy), before, clients))
}

/// Saves what captures and scripts changed (see [`execute`]) into the
/// workspace, as it is now.
fn apply_edits(
    store: &mut Store,
    ws_name: Option<&str>,
    edits: &[engine::pipeline::VarEdit],
) -> Result<()> {
    if edits.is_empty() {
        return Ok(());
    }
    let ws = store.workspace(ws_name)?;
    let mut data = engine::models::AppData {
        collections: std::mem::take(ws.collections),
        environments: std::mem::take(ws.environments),
        globals: std::mem::take(ws.globals),
        ..Default::default()
    };
    engine::pipeline::apply_variable_edits(&mut data, edits);
    *ws.collections = data.collections;
    *ws.environments = data.environments;
    *ws.globals = data.globals;
    Ok(())
}

/// Adds the send to the workspace history like the app does (errors
/// included) and, with `save_response_to`, stores the response on that
/// saved request, then saves the data file.
fn record(
    store: &mut Store,
    ws_name: Option<&str>,
    request: &RequestState,
    response: &ResponseData,
    save_response_to: Option<&str>,
) -> Result<()> {
    let ws = store.workspace(ws_name)?;
    engine::models::record_history(ws.history, request.clone(), response.clone());
    if let Some(path) = save_response_to {
        tree::get_request_mut(ws.collections, path)?.response = Some(response.clone());
    }
    store.save()
}

/// How an auth config reads in output; secrets are masked unless `reveal`.
fn describe_auth(auth: &AuthConfig, reveal: bool) -> String {
    let secret = |value: &str| {
        if reveal || value.contains("{{") {
            value.to_string()
        } else {
            "••••••".to_string()
        }
    };
    match auth.auth_type {
        AuthType::None => "none".to_string(),
        AuthType::Inherit => "inherit".to_string(),
        AuthType::Bearer => format!("bearer {}", secret(&auth.bearer_token)),
        AuthType::Basic => format!(
            "basic {}:{}",
            auth.basic_username,
            secret(&auth.basic_password)
        ),
        AuthType::ClientCredentials => format!("oauth2 client credentials ({})", auth.cc_token_url),
        AuthType::AuthorizationCode => {
            format!("oauth2 authorization code ({})", auth.ac_auth_url)
        }
        AuthType::ApiKey => format!(
            "api key {}={} ({})",
            auth.api_key_name,
            secret(&auth.api_key_value),
            match auth.api_key_in {
                ApiKeyLocation::Header => "header",
                ApiKeyLocation::Query => "query",
            }
        ),
    }
}

/// The URL a request goes to, with path parameters, variables and query
/// parameters filled in the way `networking::send_request` does. `None` when
/// it can't be resolved; sending then fails with the reason. It is only
/// for display, so secret variables show as `***`: the CLI masks them
/// everywhere unless asked to reveal them.
fn final_url(request: &RequestState, env: Option<&Environment>) -> Option<String> {
    let masked = env.map(mask_secrets);
    let (base, pairs) = engine::networking::url_and_query(request, masked.as_ref()).ok()?;
    let mut url = reqwest::Url::parse(&base).ok()?;
    if !pairs.is_empty() {
        url.query_pairs_mut().extend_pairs(pairs);
    }
    Some(url.to_string())
}

/// A copy of `env` with the value of every secret variable replaced by `***`.
/// `auth` with its literal secrets (token, password, API key, client
/// secret) shown as `***`. A `{{variable}}` stays, since it names the
/// secret rather than holding it; secret variables are masked separately.
fn mask_auth(auth: &AuthConfig) -> AuthConfig {
    let mask = |value: &mut String| {
        if !value.is_empty() && !value.contains("{{") {
            *value = "***".to_string();
        }
    };
    let mut auth = auth.clone();
    mask(&mut auth.bearer_token);
    mask(&mut auth.basic_password);
    mask(&mut auth.cc_client_secret);
    mask(&mut auth.api_key_value);
    auth
}

fn mask_secrets(env: &Environment) -> Environment {
    let mut env = env.clone();
    for var in env.variables.iter_mut().filter(|v| v.secret) {
        var.initial_value = "***".to_string();
        var.current_value = "***".to_string();
    }
    env
}

/// Prints the response and returns the exit code. In text mode the request
/// and status lines go to stderr so stdout carries only the body.
fn print_response(
    out: bool,
    method: &engine::models::HttpMethod,
    url: Option<&str>,
    outcome: &RunOutcome,
    fail: bool,
) -> i32 {
    let response = &outcome.response;
    let report = &outcome.report;
    let body_json: Option<Value> = serde_json::from_str(&response.body).ok();
    if out {
        let mut value = json!({
            "method": method,
            "url": url,
            "status": response.status,
            "status_text": response.status_text,
            "time_ms": response.time_ms,
            "size_bytes": response.size_bytes,
            "body": response.body,
        });
        if let Some(parsed) = body_json {
            value["body_json"] = parsed;
        }
        if !response.content_type.is_empty() {
            value["content_type"] = json!(response.content_type);
        }
        if !report.is_empty() {
            value["tests"] = json!(report
                .tests
                .iter()
                .map(|t| json!({ "name": t.name, "passed": t.error.is_none(), "error": t.error }))
                .collect::<Vec<_>>());
            value["script_errors"] = json!(report.errors);
            value["logs"] = json!(report.logs);
        }
        if !outcome.capture_results.is_empty() {
            value["captures"] = json!(outcome
                .capture_results
                .iter()
                // Captured values are left out: they may be secrets or come
                // from headers the output doesn't show.
                .map(|c| match &c.value {
                    Ok(_) => json!({ "variable": c.variable, "ok": true }),
                    Err(e) => json!({ "variable": c.variable, "ok": false, "error": e }),
                })
                .collect::<Vec<_>>());
        }
        say!(
            "{}",
            serde_json::to_string_pretty(&value).unwrap_or_default()
        );
    } else if response.status == 0 {
        eprintln!("{}", response.body);
    } else {
        if let Some(url) = url {
            eprintln!("{:?} {}", method, url);
        }
        eprintln!(
            "{} {}  {} ms  {} B",
            response.status, response.status_text, response.time_ms, response.size_bytes
        );
        match body_json {
            Some(parsed) => say!(
                "{}",
                serde_json::to_string_pretty(&parsed).unwrap_or_default()
            ),
            None => say!("{}", response.body),
        }
    }
    if !out {
        for line in &report.logs {
            eprintln!("log: {line}");
        }
        for error in &report.errors {
            eprintln!("script error: {error}");
        }
        for test in &report.tests {
            match &test.error {
                None => eprintln!("✓ {}", test.name),
                Some(e) => eprintln!("✗ {}: {e}", test.name),
            }
        }
        for capture in &outcome.capture_results {
            match &capture.value {
                Ok(_) => eprintln!("captured {{{{{}}}}}", capture.variable),
                Err(e) => eprintln!("capture {{{{{}}}}} failed: {e}", capture.variable),
            }
        }
    }
    let tests_failed = !report.errors.is_empty() || report.tests.iter().any(|t| t.error.is_some());
    if response.status == 0 {
        1
    } else if fail && (response.status >= 400 || tests_failed) {
        2
    } else {
        0
    }
}

fn globals_command(
    store: &mut Store,
    ws_name: Option<&str>,
    cmd: GlobalsCommand,
    out: bool,
) -> Result<()> {
    let ws = store.workspace(ws_name)?;
    let globals = ws.globals;
    let (value, text) = match cmd {
        GlobalsCommand::Show { reveal } => {
            print_variables(out, json!({ "name": "Globals" }), globals, reveal);
            return Ok(());
        }
        GlobalsCommand::Set {
            key,
            value,
            secret,
            description,
        } => {
            set_variable(globals, &key, value, secret, description);
            (
                json!({ "globals": true, "set": key }),
                format!("Set global {key}"),
            )
        }
        GlobalsCommand::Unset { key } => {
            let before = globals.len();
            globals.retain(|v| v.key != key);
            if globals.len() == before {
                bail!("there's no global variable '{}'", key);
            }
            (
                json!({ "globals": true, "unset": key }),
                format!("Removed global {key}"),
            )
        }
    };
    store.save()?;
    emit(out, value, || say!("{}", text));
    Ok(())
}

fn env_command(store: &mut Store, ws_name: Option<&str>, cmd: EnvCommand, out: bool) -> Result<()> {
    let ws = store.workspace(ws_name)?;
    let envs = ws.environments;
    let find = |envs: &[Environment], name: &str| -> Result<usize> {
        envs.iter()
            .position(|e| e.name == name)
            .ok_or_else(|| anyhow!("no environment named '{}'", name))
    };
    let (value, text) = match cmd {
        EnvCommand::List => {
            let list: Vec<Value> = envs
                .iter()
                .map(|e| json!({ "name": e.name, "active": e.is_active, "variables": e.variables.len() }))
                .collect();
            emit(out, Value::Array(list), || {
                if envs.is_empty() {
                    say!("(no environments)");
                }
                for e in envs.iter() {
                    say!(
                        "{}{} ({} variables)",
                        if e.is_active { "* " } else { "  " },
                        e.name,
                        e.variables.len()
                    );
                }
            });
            return Ok(());
        }
        EnvCommand::Show { name, reveal } => {
            let env = &envs[find(envs, &name)?];
            print_variables(
                out,
                json!({ "name": env.name, "active": env.is_active }),
                &env.variables,
                reveal,
            );
            return Ok(());
        }
        EnvCommand::Create { name } => {
            if envs.iter().any(|e| e.name == name) {
                bail!("an environment named '{}' already exists", name);
            }
            envs.push(Environment::new(name.clone()));
            (
                json!({ "created": name }),
                format!("Created environment {}", name),
            )
        }
        EnvCommand::Set {
            name,
            key,
            value,
            secret,
            description,
        } => {
            let i = find(envs, &name)?;
            set_variable(&mut envs[i].variables, &key, value, secret, description);
            (
                json!({ "environment": name, "set": key }),
                format!("Set {} in {}", key, name),
            )
        }
        EnvCommand::Unset { name, key } => {
            let i = find(envs, &name)?;
            let before = envs[i].variables.len();
            envs[i].variables.retain(|v| v.key != key);
            if envs[i].variables.len() == before {
                bail!("'{}' has no variable '{}'", name, key);
            }
            (
                json!({ "environment": name, "unset": key }),
                format!("Removed {} from {}", key, name),
            )
        }
        EnvCommand::Use { name } => {
            let i = find(envs, &name)?;
            for (j, e) in envs.iter_mut().enumerate() {
                e.is_active = j == i;
            }
            (
                json!({ "active": name }),
                format!("{} is now the active environment", name),
            )
        }
    };
    // Print only once the change is saved: a conflict restarts the command,
    // and it must not have printed anything yet.
    store.save()?;
    emit(out, value, || say!("{}", text));
    Ok(())
}

fn read_source(source: &str) -> Result<(String, Option<String>)> {
    if source.starts_with("http://") || source.starts_with("https://") {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let text = runtime.block_on(async {
            let res = reqwest::get(source).await?.error_for_status()?;
            res.text().await
        });
        let text = text.with_context(|| format!("could not download {}", source))?;
        Ok((text, Some(source.to_string())))
    } else {
        let text = std::fs::read_to_string(source)
            .with_context(|| format!("could not read {}", source))?;
        Ok((text, None))
    }
}

fn parse_import(
    content: &str,
    source_url: Option<String>,
) -> Result<(CollectionItem, Vec<Environment>)> {
    let value = engine::format::parse_json_or_yaml(content).map_err(|e| anyhow!(e))?;
    if engine::postman::is_postman_collection(&value) {
        return Ok((
            engine::postman::parse_postman(content).map_err(|e| anyhow!(e))?,
            Vec::new(),
        ));
    }
    if engine::insomnia::is_insomnia_collection(&value) {
        return engine::insomnia::parse_insomnia(content).map_err(|e| anyhow!(e));
    }
    if engine::bruno::is_bruno_collection(&value) {
        return engine::bruno::parse_bruno_json(content).map_err(|e| anyhow!(e));
    }
    let collection = engine::openapi::parse_openapi(content, source_url).map_err(|e| anyhow!(e))?;
    Ok((collection, Vec::new()))
}

fn count_requests(items: &[CollectionItem]) -> usize {
    items
        .iter()
        .map(|i| match i {
            CollectionItem::Folder { items, .. } => count_requests(items),
            CollectionItem::Request(..) => 1,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_import_reads_bruno_exports() {
        let export = r#"{"name": "Shop", "version": "1", "items": [
            {"type": "http-request", "name": "Ping", "seq": 1,
             "request": {"method": "GET", "url": "{{host}}/ping", "auth": {"mode": "inherit"}}}
        ], "environments": [{"name": "Local", "variables": [
            {"name": "host", "value": "http://localhost", "enabled": true, "secret": false}]}]}"#;
        let (collection, environments) = parse_import(export, None).unwrap();
        assert_eq!(collections::item_name(&collection), "Shop");
        assert_eq!(count_requests(std::slice::from_ref(&collection)), 1);
        assert_eq!(environments[0].name, "Local");
    }

    #[test]
    fn mask_auth_hides_literal_secrets_but_keeps_variables() {
        let auth = AuthConfig {
            auth_type: AuthType::Basic,
            basic_username: "me".into(),
            basic_password: "hunter2".into(),
            bearer_token: "{{token}}".into(),
            api_key_value: "key_live".into(),
            cc_client_secret: "s3cret".into(),
            ..AuthConfig::default()
        };
        let masked = mask_auth(&auth);
        assert_eq!(masked.basic_username, "me");
        assert_eq!(masked.basic_password, "***");
        assert_eq!(masked.bearer_token, "{{token}}");
        assert_eq!(masked.api_key_value, "***");
        assert_eq!(masked.cc_client_secret, "***");
        let json = serde_json::to_string(&masked).unwrap();
        assert!(!json.contains("hunter2") && !json.contains("key_live"));
    }

    fn auth_of(argv: &[&str]) -> Result<AuthConfig> {
        let mut full = vec!["velvet-cli", "collection", "auth", "Shop"];
        full.extend_from_slice(argv);
        match Cli::try_parse_from(full)?.command {
            Command::Collection(CollectionCommand::Auth { auth, .. }) => auth.build(),
            _ => unreachable!(),
        }
    }

    #[test]
    fn auth_args_take_one_choice_plus_api_key_in_query() {
        let auth = auth_of(&["--api-key", "k=v", "--api-key-in-query"]).unwrap();
        assert_eq!(auth.api_key_in, ApiKeyLocation::Query);
        assert_eq!(auth_of(&["--none"]).unwrap().auth_type, AuthType::None);
        assert!(auth_of(&[]).is_err());
        assert!(auth_of(&["--api-key-in-query"]).is_err());
        assert!(auth_of(&["--bearer", "t", "--basic", "a:b"]).is_err());
    }

    fn send_options(env: Option<&str>, vars: &[&str]) -> SendOptions {
        SendOptions {
            env: env.map(String::from),
            vars: vars.iter().map(|v| v.to_string()).collect(),
            save_response: false,
            fail: false,
            timeout: None,
        }
    }

    #[test]
    fn timeout_flag_overrides_the_app_setting() {
        let settings = engine::network::NetworkSettings {
            timeout_secs: Some(10),
            ..Default::default()
        };
        let mut send = send_options(None, &[]);
        assert_eq!(send.network(&settings).timeout_secs, Some(10));
        send.timeout = Some(0);
        assert_eq!(send.network(&settings).timeout(), None);
    }

    #[test]
    fn scope_layers_collection_then_environment_then_overrides() {
        let mut active = Environment::new("Dev");
        active.is_active = true;
        active.variables = vec![EnvVariable::new("token", "env")];
        let collection = vec![
            EnvVariable::new("base_url", "https://coll"),
            EnvVariable::new("token", "coll"),
        ];

        let scope = pick_environment(&[active.clone()], &collection, &send_options(None, &[]))
            .unwrap()
            .unwrap();
        assert_eq!(scope.value_of("base_url"), Some("https://coll"));
        assert_eq!(scope.value_of("token"), Some("env"));

        let scope = pick_environment(&[active], &collection, &send_options(None, &["token=cli"]))
            .unwrap()
            .unwrap();
        assert_eq!(scope.value_of("token"), Some("cli"));
    }

    #[test]
    fn displayed_url_is_the_one_sent() {
        let request =
            engine::curl::parse_curl("curl 'https://x.dev/s?filter%5Bstatus%5D=active&q=a%20b'")
                .unwrap();
        assert_eq!(
            final_url(&request, None).unwrap(),
            "https://x.dev/s?filter%5Bstatus%5D=active&q=a+b"
        );
    }

    #[test]
    fn displayed_url_masks_secret_variables() {
        let mut env = Environment::new("Prod");
        let mut key = EnvVariable::new("apiKey", "XYZ");
        key.secret = true;
        env.variables = vec![EnvVariable::new("host", "https://maps.example.com"), key];
        let mut request = RequestState::new(engine::models::HttpMethod::GET);
        request.url = "{{host}}/geocode/{{apiKey}}?key={{apiKey}}".to_string();
        request.params = vec![("sig", "{{apiKey}}").into()];

        let url = final_url(&request, Some(&env)).unwrap();
        assert!(!url.contains("XYZ"), "{}", url);
        assert!(
            url.starts_with("https://maps.example.com/geocode/***?"),
            "{}",
            url
        );
        assert!(
            url.contains("key=***") && url.contains("sig=***"),
            "{}",
            url
        );
    }

    #[test]
    fn scope_is_none_without_any_variables_and_errors_on_unknown_env() {
        assert!(pick_environment(&[], &[], &send_options(None, &[]))
            .unwrap()
            .is_none());
        assert!(pick_environment(&[], &[], &send_options(Some("Nope"), &[])).is_err());
    }
}
