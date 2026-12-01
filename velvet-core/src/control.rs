//! Live control of a running Velvet app over a local Unix socket, or on
//! Windows a loopback TCP port.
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
//! needed. Windows uses loopback TCP with a token instead (see `tcp`).

use crate::models::{
    AppData, CollectionItem, EnvVariable, Environment, RequestState, WorkspaceEntry,
};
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
    let in_config_dir = directories::ProjectDirs::from("com", "velvet", "Velvet")
        .map(|dirs| dirs.config_dir().join(SOCKET_FILE_NAME))?;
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
    /// The workspace's global variables. `None` from a velvet-cli that
    /// predates globals, which leaves them as they are.
    #[serde(default)]
    pub globals: Option<Vec<EnvVariable>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceLibrary {
    pub id: String,
    pub collections: Vec<CollectionItem>,
    pub environments: Vec<Environment>,
    pub history: Vec<RequestState>,
    #[serde(default)]
    pub globals: Option<Vec<EnvVariable>>,
}

impl Library {
    pub fn of(data: &AppData) -> Self {
        Self {
            active_workspace_id: data.active_workspace_id.clone(),
            collections: data.collections.clone(),
            environments: data.environments.clone(),
            history: data.history.clone(),
            other_workspaces: data
                .other_workspaces
                .iter()
                .map(WorkspaceLibrary::of)
                .collect(),
            globals: Some(data.globals.clone()),
        }
    }

    /// Writes this library into `data`. Workspaces are matched by id; one
    /// that `data` no longer has is skipped rather than recreated.
    pub fn apply_to(self, data: &mut AppData) {
        data.collections = self.collections;
        data.environments = self.environments;
        data.history = self.history;
        if let Some(globals) = self.globals {
            data.globals = globals;
        }
        for incoming in self.other_workspaces {
            if let Some(entry) = data
                .other_workspaces
                .iter_mut()
                .find(|w| w.id == incoming.id)
            {
                entry.collections = incoming.collections;
                entry.environments = incoming.environments;
                entry.history = incoming.history;
                if let Some(globals) = incoming.globals {
                    entry.globals = globals;
                }
            }
        }
        // Requests the CLI added have no id yet.
        data.upgrade_ids();
    }
}

impl WorkspaceLibrary {
    fn of(entry: &WorkspaceEntry) -> Self {
        Self {
            id: entry.id.clone(),
            collections: entry.collections.clone(),
            environments: entry.environments.clone(),
            history: entry.history.clone(),
            globals: Some(entry.globals.clone()),
        }
    }
}

/// A fingerprint of `data`'s library. It changes whenever a collection,
/// environment, global, history entry or the active workspace changes, which is how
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
    Put {
        revision: String,
        library: Library,
    },
    /// Bring the window to the front; sent by a second launch of the app.
    Focus,
}

/// The app's data as the socket thread sees it. The window keeps it in step
/// with its own state, and the socket thread answers from it directly, so
/// the CLI never waits on the window: macOS throttles the web view of a
/// window in the background, which pauses the app's async tasks.
#[derive(Debug, Default)]
pub struct Mirror {
    pub data: AppData,
    pub data_file: Option<PathBuf>,
    /// Puts accepted so far. The window records the last one it applied in
    /// `applied_puts`; until they match, the mirror is ahead of the window
    /// and must not be overwritten by it.
    pub puts: u64,
    pub applied_puts: u64,
}

impl Mirror {
    /// Takes the window's latest data, unless a put the window hasn't
    /// applied yet is pending (it would be undone).
    pub fn sync_from_window(&mut self, data: &AppData, data_file: Option<PathBuf>) {
        if self.puts == self.applied_puts {
            self.data = data.clone();
            self.data_file = data_file;
        }
    }
}

/// What the socket thread hands the window after a put.
#[derive(Debug)]
pub enum WindowEvent {
    /// Apply this library; it is the result of put number `put`.
    Apply {
        library: Library,
        put: u64,
    },
    Focus,
}

/// Answers `request` from `mirror`, saving the data file itself after a put
/// so the change is on disk even if the window is stalled. Returns the
/// response and what the window should do, if anything.
pub fn serve_request(
    mirror: &std::sync::Mutex<Mirror>,
    request: ControlRequest,
) -> (Value, Option<WindowEvent>) {
    if let ControlRequest::Focus = request {
        return (json!({ "ok": true }), Some(WindowEvent::Focus));
    }
    let mut mirror = match mirror.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let data_file = mirror.data_file.clone();
    let (response, changed) = handle(&mut mirror.data, data_file.clone(), request);
    if !changed {
        return (response, None);
    }
    if let Some(path) = &data_file {
        crate::persistence::save_app_data_to(path, &mirror.data);
    }
    mirror.puts += 1;
    let event = WindowEvent::Apply {
        library: Library::of(&mirror.data),
        put: mirror.puts,
    };
    (response, Some(event))
}

/// Answers `request` against the app's in-memory `data`. Returns the
/// response, and whether `data` was changed.
pub fn handle(
    data: &mut AppData,
    data_file: Option<PathBuf>,
    request: ControlRequest,
) -> (Value, bool) {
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
        ControlRequest::Put {
            revision: base,
            library,
        } => {
            if base != revision(data) {
                return (json!({ "ok": false, "error": CONFLICT_ERROR }), false);
            }
            library.apply_to(data);
            (json!({ "ok": true, "revision": revision(data) }), true)
        }
        ControlRequest::Focus => (json!({ "ok": true }), false),
    }
}

/// How long either side waits for the other before giving up.
#[cfg(any(unix, windows, test))]
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
/// How often a Velvet that found live control taken tries again.
#[cfg(unix)]
const RETRY_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// Answers one request line from a client.
#[cfg(any(unix, windows, test))]
fn answer(line: &str, mirror: &std::sync::Mutex<Mirror>, notify: &dyn Fn(WindowEvent)) -> Value {
    match serde_json::from_str::<ControlRequest>(line) {
        Err(err) => json!({ "ok": false, "error": format!("bad request: {}", err) }),
        Ok(request) => {
            let (response, event) = serve_request(mirror, request);
            if let Some(event) = event {
                notify(event);
            }
            response
        }
    }
}

/// Writes `lines` to the app and reads its one-line answer.
#[cfg(any(unix, windows, test))]
fn exchange(
    mut reader: impl std::io::BufRead,
    mut writer: impl std::io::Write,
    lines: &[String],
) -> std::io::Result<Value> {
    for line in lines {
        writeln!(writer, "{}", line)?;
    }
    writer.flush()?;
    let mut answer = String::new();
    reader.read_line(&mut answer)?;
    serde_json::from_str(&answer).map_err(|err| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("bad response from Velvet: {}", err),
        )
    })
}

#[cfg(unix)]
#[allow(unused_imports)] // the CLI only sends, the app only listens
pub use unix::{listen, send};

#[cfg(windows)]
#[allow(unused_imports)] // the CLI only sends, the app only listens
pub use tcp::{listen, send};

#[cfg(unix)]
mod unix {
    use super::{answer, exchange, socket_path, ControlRequest, Mirror, WindowEvent};
    use super::{RETRY_EVERY, TIMEOUT};
    use serde_json::Value;
    use std::io::{BufRead, BufReader, ErrorKind, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::{Arc, Mutex};

    /// Answers requests on [`socket_path`] from `mirror` on background
    /// threads, passing what the window must do to `notify`. If another
    /// Velvet holds the socket, keeps trying in the background and takes over
    /// once it quits. A socket file left behind by a crash is replaced.
    pub fn listen(
        mirror: Arc<Mutex<Mirror>>,
        notify: impl Fn(WindowEvent) + Send + Sync + 'static,
    ) -> std::io::Result<()> {
        let path = socket_path()
            .ok_or_else(|| std::io::Error::new(ErrorKind::NotFound, "no config directory"))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let notify = Arc::new(notify);
        std::thread::Builder::new()
            .name("velvet-control".into())
            .spawn(move || {
                let listener = loop {
                    match bind(&path) {
                        Ok(listener) => break listener,
                        Err(err) if err.kind() == ErrorKind::AddrInUse => {
                            std::thread::sleep(RETRY_EVERY)
                        }
                        Err(err) => {
                            eprintln!("velvet: live control is off: {}", err);
                            return;
                        }
                    }
                };
                for stream in listener.incoming().flatten() {
                    let (mirror, notify) = (mirror.clone(), notify.clone());
                    std::thread::spawn(move || serve(stream, &mirror, &*notify));
                }
            })?;
        Ok(())
    }

    fn bind(path: &std::path::Path) -> std::io::Result<UnixListener> {
        if path.exists() {
            if UnixStream::connect(path).is_ok() {
                return Err(std::io::Error::new(
                    ErrorKind::AddrInUse,
                    "another Velvet is already listening",
                ));
            }
            std::fs::remove_file(path)?;
        }
        let listener = UnixListener::bind(path)?;
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        Ok(listener)
    }

    fn serve(stream: UnixStream, mirror: &Mutex<Mirror>, notify: &dyn Fn(WindowEvent)) {
        let _ = stream.set_read_timeout(Some(TIMEOUT));
        let _ = stream.set_write_timeout(Some(TIMEOUT));
        let mut line = String::new();
        if BufReader::new(&stream).read_line(&mut line).is_err() {
            return;
        }
        let response = answer(&line, mirror, notify);
        let mut writer = &stream;
        let _ = writeln!(writer, "{}", response);
    }

    /// Sends `request` to a running Velvet. `Ok(None)` means nothing is
    /// listening, i.e. the app is closed (or too old to have live control).
    pub fn send(request: &ControlRequest) -> std::io::Result<Option<Value>> {
        let Some(path) = socket_path() else {
            return Ok(None);
        };
        let stream = match UnixStream::connect(&path) {
            Ok(stream) => stream,
            Err(err)
                if matches!(
                    err.kind(),
                    ErrorKind::NotFound | ErrorKind::ConnectionRefused
                ) =>
            {
                return Ok(None)
            }
            Err(err) => return Err(err),
        };
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        exchange(
            BufReader::new(&stream),
            &stream,
            &[serde_json::to_string(request)?],
        )
        .map(Some)
    }
}

/// Live control where there are no Unix sockets (Windows): the app listens
/// on a loopback TCP port and writes the port and a random token to
/// [`ENDPOINT_FILE_NAME`] in its config directory, which only this user can
/// read. Other users on the machine can reach the port, so both sides prove
/// they know the token:
///
/// 1. The client sends a random challenge.
/// 2. The app answers with an HMAC of it keyed by the token. A client that
///    gets anything else is talking to some other program (one that took
///    the port after Velvet quit) and treats the app as closed.
/// 3. The client sends the token, then its request. The app closes a
///    connection with the wrong token unanswered.
///
/// While it runs, the app also holds a lock on [`LOCK_FILE_NAME`] next to
/// the endpoint file. A client that can take the lock knows the app is
/// closed without connecting (a refused connection on Windows takes about
/// two seconds), and a second app waits on the lock until the first quits.
#[cfg(any(windows, test))]
mod tcp {
    use super::TIMEOUT;
    use super::{answer, exchange, ControlRequest, Mirror, WindowEvent};
    use crate::crypto::{hex, hmac_sha256};
    use serde::{Deserialize, Serialize};
    use serde_json::Value;
    use std::io::{BufRead, BufReader, ErrorKind, Write};
    use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    pub const ENDPOINT_FILE_NAME: &str = "velvet-control.json";
    pub const LOCK_FILE_NAME: &str = "velvet-control.lock";

    fn lock_path(endpoint: &Path) -> PathBuf {
        endpoint.with_file_name(LOCK_FILE_NAME)
    }

    fn open_lock(endpoint: &Path) -> std::io::Result<std::fs::File> {
        std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(lock_path(endpoint))
    }

    /// The app's answer to `challenge`.
    fn proof(token: &str, challenge: &str) -> String {
        hex(&hmac_sha256(
            token.as_bytes(),
            format!("velvet-app:{challenge}").as_bytes(),
        ))
    }

    fn random_hex() -> std::io::Result<String> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
        Ok(hex(&bytes))
    }

    #[derive(Serialize, Deserialize)]
    struct Endpoint {
        port: u16,
        token: String,
    }

    #[allow(dead_code)] // only the Windows build uses the default location
    fn endpoint_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("com", "velvet", "Velvet")
            .map(|dirs| dirs.config_dir().join(ENDPOINT_FILE_NAME))
    }

    #[allow(dead_code)]
    pub fn listen(
        mirror: Arc<Mutex<Mirror>>,
        notify: impl Fn(WindowEvent) + Send + Sync + 'static,
    ) -> std::io::Result<()> {
        let path = endpoint_path()
            .ok_or_else(|| std::io::Error::new(ErrorKind::NotFound, "no config directory"))?;
        listen_at(path, mirror, notify)
    }

    #[allow(dead_code)]
    pub fn send(request: &ControlRequest) -> std::io::Result<Option<Value>> {
        match endpoint_path() {
            Some(path) => send_to(&path, request),
            None => Ok(None),
        }
    }

    /// Like the Unix `listen`, with the endpoint written to `path`.
    pub fn listen_at(
        path: PathBuf,
        mirror: Arc<Mutex<Mirror>>,
        notify: impl Fn(WindowEvent) + Send + Sync + 'static,
    ) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let notify = Arc::new(notify);
        std::thread::Builder::new()
            .name("velvet-control".into())
            .spawn(move || {
                // Held until the app quits; another Velvet holding it keeps
                // the endpoint until then.
                let held = open_lock(&path).and_then(|lock| lock.lock().map(|()| lock));
                let _held = match held {
                    Ok(lock) => lock,
                    Err(err) => {
                        eprintln!("velvet: live control is off: {}", err);
                        return;
                    }
                };
                let (listener, token) = match bind(&path) {
                    Ok(bound) => bound,
                    Err(err) => {
                        eprintln!("velvet: live control is off: {}", err);
                        return;
                    }
                };
                let token = Arc::new(token);
                for stream in listener.incoming().flatten() {
                    let (mirror, notify, token) = (mirror.clone(), notify.clone(), token.clone());
                    std::thread::spawn(move || serve(stream, &token, &mirror, &*notify));
                }
            })?;
        Ok(())
    }

    fn bind(path: &Path) -> std::io::Result<(TcpListener, String)> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let token = random_hex()?;
        let endpoint = Endpoint {
            port: listener.local_addr()?.port(),
            token: token.clone(),
        };
        // Written whole and then renamed, so a client never reads half of it.
        let partial = path.with_extension("json.partial");
        write_private(&partial, serde_json::to_string(&endpoint)?.as_bytes())?;
        std::fs::rename(&partial, path)?;
        Ok((listener, token))
    }

    #[cfg(unix)]
    fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(bytes)
    }

    /// The config directory under %APPDATA% is readable by this user only.
    #[cfg(not(unix))]
    fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        std::fs::write(path, bytes)
    }

    fn serve(stream: TcpStream, token: &str, mirror: &Mutex<Mirror>, notify: &dyn Fn(WindowEvent)) {
        let _ = stream.set_read_timeout(Some(TIMEOUT));
        let _ = stream.set_write_timeout(Some(TIMEOUT));
        let mut reader = BufReader::new(&stream);
        let mut challenge = String::new();
        if reader.read_line(&mut challenge).is_err() {
            return;
        }
        let mut writer = &stream;
        if writeln!(writer, "{}", proof(token, challenge.trim_end())).is_err() {
            return;
        }
        let mut sent_token = String::new();
        if reader.read_line(&mut sent_token).is_err() || !same(sent_token.trim_end(), token) {
            return;
        }
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            return;
        }
        let response = answer(&line, mirror, notify);
        let _ = writeln!(writer, "{}", response);
    }

    /// Compares in time that doesn't depend on where they differ.
    fn same(a: &str, b: &str) -> bool {
        a.len() == b.len()
            && a.bytes()
                .zip(b.bytes())
                .fold(0, |acc, (x, y)| acc | (x ^ y))
                == 0
    }

    /// Like the Unix `send`, reading the endpoint from `path`. Nothing
    /// holding the lock, no endpoint file, a port nobody answers on, or an
    /// answer without the right proof all mean the app is closed.
    pub fn send_to(path: &Path, request: &ControlRequest) -> std::io::Result<Option<Value>> {
        match open_lock(path) {
            Ok(lock) => match lock.try_lock() {
                // Nobody holds it: Velvet isn't running.
                Ok(()) => return Ok(None),
                Err(std::fs::TryLockError::WouldBlock) => {}
                Err(std::fs::TryLockError::Error(err)) => return Err(err),
            },
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err),
        }
        let endpoint: Endpoint = match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(endpoint) => endpoint,
                Err(_) => return Ok(None),
            },
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err),
        };
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, endpoint.port));
        let stream = match TcpStream::connect_timeout(&address, TIMEOUT) {
            Ok(stream) => stream,
            Err(err)
                if matches!(
                    err.kind(),
                    ErrorKind::ConnectionRefused | ErrorKind::TimedOut
                ) =>
            {
                return Ok(None)
            }
            Err(err) => return Err(err),
        };
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let challenge = random_hex()?;
        let mut reader = BufReader::new(&stream);
        let mut writer = &stream;
        let mut answer = String::new();
        let answered = writeln!(writer, "{challenge}")
            .and_then(|()| reader.read_line(&mut answer).map(|_| ()));
        if answered.is_err() || !same(answer.trim_end(), &proof(&endpoint.token, &challenge)) {
            // Not Velvet: never send it the token or the request.
            return Ok(None);
        }
        let lines = [endpoint.token, serde_json::to_string(request)?];
        exchange(reader, writer, &lines).map(Some)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::models::Environment;

        #[test]
        fn a_closed_app_is_known_from_its_free_lock() {
            let dir =
                std::env::temp_dir().join(format!("velvet-tcp-{}", crate::collections::new_id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(ENDPOINT_FILE_NAME);
            // A stale endpoint from an app that quit.
            std::fs::write(&path, r#"{"port":1,"token":"t"}"#).unwrap();
            assert!(send_to(&path, &ControlRequest::Get).unwrap().is_none());
            let _ = std::fs::remove_dir_all(dir);
        }

        #[test]
        fn another_program_on_the_port_never_gets_the_token() {
            let dir =
                std::env::temp_dir().join(format!("velvet-tcp-{}", crate::collections::new_id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(ENDPOINT_FILE_NAME);
            // Velvet looks alive (its lock is held) but the port belongs to
            // an impostor that answers everything with ok.
            let lock = open_lock(&path).unwrap();
            lock.lock().unwrap();
            let impostor = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let port = impostor.local_addr().unwrap().port();
            std::fs::write(
                &path,
                format!(r#"{{"port":{port},"token":"secret-token"}}"#),
            )
            .unwrap();
            let heard = std::thread::spawn(move || {
                let (stream, _) = impostor.accept().unwrap();
                stream.set_read_timeout(Some(TIMEOUT)).unwrap();
                let mut reader = BufReader::new(&stream);
                let mut writer = &stream;
                let mut heard = String::new();
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                heard.push_str(&line);
                writeln!(writer, r#"{{"ok":true}}"#).unwrap();
                while reader.read_line(&mut line).unwrap_or(0) > 0 {
                    heard.push_str(&line);
                }
                heard
            });
            assert!(send_to(&path, &ControlRequest::Focus).unwrap().is_none());
            assert!(!heard.join().unwrap().contains("secret-token"));
            let _ = std::fs::remove_dir_all(dir);
        }

        #[test]
        fn requests_need_the_token_and_reach_the_mirror() {
            let dir =
                std::env::temp_dir().join(format!("velvet-tcp-{}", crate::collections::new_id()));
            let path = dir.join(ENDPOINT_FILE_NAME);
            // Nothing listening yet.
            assert!(send_to(&path, &ControlRequest::Get).unwrap().is_none());

            let mirror = Arc::new(Mutex::new(Mirror::default()));
            let (sender, events) = std::sync::mpsc::channel();
            listen_at(path.clone(), mirror.clone(), move |event| {
                let _ = sender.send(event);
            })
            .unwrap();
            let started = std::time::Instant::now();
            while !path.exists() && started.elapsed() < TIMEOUT {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }

            let got = send_to(&path, &ControlRequest::Get).unwrap().unwrap();
            assert_eq!(got["ok"], true);
            let mut library = crate::control::Library::of(&mirror.lock().unwrap().data);
            library.environments.push(Environment::new("Dev"));
            let put = ControlRequest::Put {
                revision: got["revision"].as_str().unwrap().to_string(),
                library,
            };
            assert_eq!(send_to(&path, &put).unwrap().unwrap()["ok"], true);
            assert_eq!(mirror.lock().unwrap().data.environments[0].name, "Dev");
            assert!(matches!(
                events.recv_timeout(TIMEOUT).unwrap(),
                WindowEvent::Apply { .. }
            ));

            // A client that proves nothing and sends a wrong token gets no
            // answer.
            let endpoint: Endpoint =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, endpoint.port)).unwrap();
            stream.set_read_timeout(Some(TIMEOUT)).unwrap();
            let lines = [
                "c".to_string(),
                "wrong".to_string(),
                r#"{"op":"get"}"#.to_string(),
            ];
            let mut reader = BufReader::new(&stream);
            let mut writer = &stream;
            for line in &lines {
                writeln!(writer, "{line}").unwrap();
            }
            let mut proof_line = String::new();
            reader.read_line(&mut proof_line).unwrap();
            let mut rest = String::new();
            assert_eq!(reader.read_line(&mut rest).unwrap_or(0), 0);

            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Environment;

    #[test]
    fn put_applies_only_at_the_current_revision() {
        let mut data = AppData::default();
        let base = revision(&data);

        let mut library = Library::of(&data);
        library.environments.push(Environment::new("Dev"));
        let (response, changed) = handle(
            &mut data,
            None,
            ControlRequest::Put {
                revision: base.clone(),
                library: library.clone(),
            },
        );
        assert_eq!(response["ok"], true);
        assert!(changed);
        assert_eq!(data.environments[0].name, "Dev");
        assert_ne!(revision(&data), base);

        // A second put from the same stale base is refused.
        let (response, changed) = handle(
            &mut data,
            None,
            ControlRequest::Put {
                revision: base,
                library,
            },
        );
        assert_eq!(response["error"], CONFLICT_ERROR);
        assert!(!changed);
    }

    #[test]
    fn library_leaves_tabs_and_window_alone() {
        let mut data = AppData {
            active_tab_id: 7,
            ..AppData::default()
        };
        let mut library = Library::of(&data);
        library.collections.clear();
        library.apply_to(&mut data);
        assert_eq!(data.active_tab_id, 7);
    }

    #[test]
    fn library_carries_globals_and_an_older_cli_keeps_them() {
        let mut data = AppData::default();
        let mut library = Library::of(&data);
        library.globals = Some(vec![EnvVariable::new("token", "abc")]);
        library.apply_to(&mut data);
        assert_eq!(data.globals.len(), 1);

        // A put from a velvet-cli without globals has none in it.
        let mut old = serde_json::to_value(Library::of(&AppData::default())).unwrap();
        old.as_object_mut().unwrap().remove("globals");
        let old: Library = serde_json::from_value(old).unwrap();
        old.apply_to(&mut data);
        assert_eq!(data.globals.len(), 1);
    }

    #[test]
    fn put_saves_the_file_and_holds_off_window_syncs_until_applied() {
        let dir = std::env::temp_dir().join(format!("velvet-mirror-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("app_data.json");
        let mirror = std::sync::Mutex::new(Mirror {
            data_file: Some(file.clone()),
            ..Mirror::default()
        });

        let (base, mut library) = {
            let mirror = mirror.lock().unwrap();
            (revision(&mirror.data), Library::of(&mirror.data))
        };
        library.environments.push(Environment::new("Dev"));
        let (response, event) = serve_request(
            &mirror,
            ControlRequest::Put {
                revision: base,
                library,
            },
        );
        assert_eq!(response["ok"], true);
        let Some(WindowEvent::Apply { put, .. }) = event else {
            panic!("expected an apply event")
        };
        let saved = crate::persistence::read_data_file(&file).unwrap();
        assert_eq!(saved.environments[0].name, "Dev");

        // The window hasn't applied the put yet: its stale data is ignored.
        mirror
            .lock()
            .unwrap()
            .sync_from_window(&AppData::default(), Some(file.clone()));
        assert_eq!(mirror.lock().unwrap().data.environments.len(), 1);

        // Once it has, the window is the source again.
        mirror.lock().unwrap().applied_puts = put;
        mirror
            .lock()
            .unwrap()
            .sync_from_window(&AppData::default(), Some(file));
        assert!(mirror.lock().unwrap().data.environments.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn request_wire_format() {
        let get: ControlRequest = serde_json::from_str(r#"{"op":"get"}"#).unwrap();
        assert!(matches!(get, ControlRequest::Get));
    }
}
