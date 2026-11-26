//! Live control of a running Velvet app over a local Unix socket.
//!
//! While Velvet is open it keeps its data in memory and writes it back on
//! every change, so anything that edits `app_data.json` behind its back is
//! lost. Instead, the app listens on a socket in its config directory, and
//! `velvet-cli` sends its changes there: the app applies them to its
//! in-memory data, the sidebar updates right away, and the app saves as
//! usual.
//!
//! The protocol is one JSON request and one JSON response per connection,
//! each on a single line:
//!
//! - `{"op":"get"}` returns the app's data, the data file it uses and a
//!   `revision` of its library (collections, environments and history).
//! - `{"op":"put","revision":"...","library":{...}}` replaces the library,
//!   but only if it is still at `revision`. Otherwise it answers
//!   `{"ok":false,"error":"conflict"}` and the client starts over.
//!
//! A Unix socket is only reachable by the user who owns it, so no token is
//! needed. On other platforms there is no live mode and the CLI writes the
//! data file directly.

use crate::engine::models::{AppData, CollectionItem, Environment, RequestState, WorkspaceEntry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;

pub const SOCKET_FILE_NAME: &str = "velvet.sock";

/// The response `error` for a put whose base revision is stale.
pub const CONFLICT_ERROR: &str = "conflict";

/// Where a running Velvet listens. It sits in the config directory rather
/// than the data folder, so it stays put when the data folder is moved.
/// Socket paths are limited to about 100 bytes, so a config directory deeper
/// than that falls back to a directory only this user can reach: the
/// per-user temp directory on macOS, `$XDG_RUNTIME_DIR` elsewhere. Never the
/// shared `/tmp`, where another user could own the socket. With no such
/// directory there is no live mode.
pub fn socket_path() -> Option<PathBuf> {
    const MAX_SOCKET_PATH_BYTES: usize = 100;
    let short = |path: PathBuf| (path.as_os_str().len() < MAX_SOCKET_PATH_BYTES).then_some(path);
    let in_config_dir =
        directories::ProjectDirs::from("com", "velvet", "Velvet").map(|dirs| dirs.config_dir().join(SOCKET_FILE_NAME))?;
    short(in_config_dir).or_else(|| {
        let private_dir = if cfg!(target_os = "macos") {
            // $TMPDIR on macOS is /var/folders/.../T, owned by the user with mode 0700.
            std::env::temp_dir()
        } else {
            PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?)
        };
        short(private_dir.join(SOCKET_FILE_NAME))
    })
}

/// The part of `AppData` that the CLI changes: everything in the sidebar
/// and history, for the active workspace and the others. Window state, tabs
/// and settings stay with the app.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Library {
    pub active_workspace_id: String,
    pub collections: Vec<CollectionItem>,
    pub environments: Vec<Environment>,
    pub history: Vec<RequestState>,
    pub other_workspaces: Vec<WorkspaceLibrary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceLibrary {
    pub id: String,
    pub collections: Vec<CollectionItem>,
    pub environments: Vec<Environment>,
    pub history: Vec<RequestState>,
}

impl Library {
    pub fn of(data: &AppData) -> Self {
        Self {
            active_workspace_id: data.active_workspace_id.clone(),
            collections: data.collections.clone(),
            environments: data.environments.clone(),
            history: data.history.clone(),
            other_workspaces: data.other_workspaces.iter().map(WorkspaceLibrary::of).collect(),
        }
    }

    /// Writes this library into `data`. Workspaces are matched by id; one
    /// that `data` no longer has is skipped rather than recreated.
    pub fn apply_to(self, data: &mut AppData) {
        data.collections = self.collections;
        data.environments = self.environments;
        data.history = self.history;
        for incoming in self.other_workspaces {
            if let Some(entry) = data.other_workspaces.iter_mut().find(|w| w.id == incoming.id) {
                entry.collections = incoming.collections;
                entry.environments = incoming.environments;
                entry.history = incoming.history;
            }
        }
    }
}

impl WorkspaceLibrary {
    fn of(entry: &WorkspaceEntry) -> Self {
        Self {
            id: entry.id.clone(),
            collections: entry.collections.clone(),
            environments: entry.environments.clone(),
            history: entry.history.clone(),
        }
    }
}

/// A fingerprint of `data`'s library. It changes whenever a collection,
/// environment, history entry or the active workspace changes, which is how
/// a put notices that the app was edited since the client's get.
pub fn revision(data: &AppData) -> String {
    use std::hash::{Hash, Hasher};
    let text = serde_json::to_string(&Library::of(data)).unwrap_or_default();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// A request sent to the app.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ControlRequest {
    Get,
    Put { revision: String, library: Library },
}

/// Answers `request` against the app's in-memory `data`. Returns the
/// response, and whether `data` was changed.
pub fn handle(data: &mut AppData, data_file: Option<PathBuf>, request: ControlRequest) -> (Value, bool) {
    match request {
        ControlRequest::Get => (
            json!({
                "ok": true,
                "revision": revision(data),
                "data_file": data_file,
                "data": data,
            }),
            false,
        ),
        ControlRequest::Put { revision: base, library } => {
            if base != revision(data) {
                return (json!({ "ok": false, "error": CONFLICT_ERROR }), false);
            }
            library.apply_to(data);
            (json!({ "ok": true, "revision": revision(data) }), true)
        }
    }
}

#[cfg(unix)]
#[allow(unused_imports)] // the CLI only sends, the app only listens
pub use unix::{listen, send, Incoming};

#[cfg(unix)]
mod unix {
    use super::{socket_path, ControlRequest};
    use serde_json::{json, Value};
    use std::io::{BufRead, BufReader, ErrorKind, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::time::Duration;

    /// How long either side waits for the other before giving up.
    const TIMEOUT: Duration = Duration::from_secs(10);

    /// A request that reached the app, with where to send its response.
    pub struct Incoming {
        pub request: ControlRequest,
        pub reply: std::sync::mpsc::Sender<Value>,
    }

    /// Starts listening on [`socket_path`] on a background thread, passing
    /// each request to `deliver`. Fails if another Velvet already answers
    /// on the socket; a socket file left behind by a crash is replaced.
    pub fn listen(deliver: impl Fn(Incoming) -> bool + Send + Sync + 'static) -> std::io::Result<()> {
        let path = socket_path().ok_or_else(|| std::io::Error::new(ErrorKind::NotFound, "no config directory"))?;
        if path.exists() {
            if UnixStream::connect(&path).is_ok() {
                return Err(std::io::Error::new(ErrorKind::AddrInUse, "another Velvet is already listening"));
            }
            std::fs::remove_file(&path)?;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let listener = UnixListener::bind(&path)?;
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        }
        let deliver = std::sync::Arc::new(deliver);
        std::thread::Builder::new().name("velvet-control".into()).spawn(move || {
            for stream in listener.incoming().flatten() {
                let deliver = deliver.clone();
                std::thread::spawn(move || serve(stream, &*deliver));
            }
        })?;
        Ok(())
    }

    fn serve(stream: UnixStream, deliver: &dyn Fn(super::Incoming) -> bool) {
        let _ = stream.set_read_timeout(Some(TIMEOUT));
        let _ = stream.set_write_timeout(Some(TIMEOUT));
        let mut line = String::new();
        if BufReader::new(&stream).read_line(&mut line).is_err() {
            return;
        }
        let response = match serde_json::from_str::<ControlRequest>(&line) {
            Err(err) => json!({ "ok": false, "error": format!("bad request: {}", err) }),
            Ok(request) => {
                let (reply, receive) = std::sync::mpsc::channel();
                if !deliver(super::Incoming { request, reply }) {
                    json!({ "ok": false, "error": "Velvet is shutting down" })
                } else {
                    receive
                        .recv_timeout(TIMEOUT)
                        .unwrap_or_else(|_| json!({ "ok": false, "error": "Velvet did not answer in time" }))
                }
            }
        };
        let mut writer = &stream;
        let _ = writeln!(writer, "{}", response);
    }

    /// Sends `request` to a running Velvet. `Ok(None)` means nothing is
    /// listening, i.e. the app is closed (or too old to have live control).
    #[allow(dead_code)] // used by velvet-cli
    pub fn send(request: &ControlRequest) -> std::io::Result<Option<Value>> {
        let Some(path) = socket_path() else { return Ok(None) };
        let stream = match UnixStream::connect(&path) {
            Ok(stream) => stream,
            Err(err) if matches!(err.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => return Ok(None),
            Err(err) => return Err(err),
        };
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let mut writer = &stream;
        writeln!(writer, "{}", serde_json::to_string(request)?)?;
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line)?;
        let value = serde_json::from_str(&line)
            .map_err(|err| std::io::Error::new(ErrorKind::InvalidData, format!("bad response from Velvet: {}", err)))?;
        Ok(Some(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::models::Environment;

    #[test]
    fn put_applies_only_at_the_current_revision() {
        let mut data = AppData::default();
        let base = revision(&data);

        let mut library = Library::of(&data);
        library.environments.push(Environment::new("Dev"));
        let (response, changed) = handle(&mut data, None, ControlRequest::Put { revision: base.clone(), library: library.clone() });
        assert_eq!(response["ok"], true);
        assert!(changed);
        assert_eq!(data.environments[0].name, "Dev");
        assert_ne!(revision(&data), base);

        // A second put from the same stale base is refused.
        let (response, changed) = handle(&mut data, None, ControlRequest::Put { revision: base, library });
        assert_eq!(response["error"], CONFLICT_ERROR);
        assert!(!changed);
    }

    #[test]
    fn library_leaves_tabs_and_window_alone() {
        let mut data = AppData::default();
        data.active_tab_id = 7;
        let mut library = Library::of(&data);
        library.collections.clear();
        library.apply_to(&mut data);
        assert_eq!(data.active_tab_id, 7);
    }

    #[test]
    fn request_wire_format() {
        let get: ControlRequest = serde_json::from_str(r#"{"op":"get"}"#).unwrap();
        assert!(matches!(get, ControlRequest::Get));
    }
}
