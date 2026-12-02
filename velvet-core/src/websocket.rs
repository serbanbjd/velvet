//! WebSocket requests: connecting, sending and receiving messages.
//!
//! The opening handshake is an ordinary HTTP request sent through the
//! [`Clients`], so it gets the request's params, headers, auth and
//! `{{variables}}`, plus the app's proxy, certificates and cookies, exactly
//! like an HTTP request. Once the server answers `101 Switching Protocols`,
//! tungstenite speaks the WebSocket protocol over that same connection.
//!
//! The app keeps a [`WsLog`] on the request (its state and the messages
//! sent and received) and drives a connection with [`run_session`].

use crate::models::{record_history, AppData, BodyType, Environment, RequestState, ResponseData};
use crate::network::Clients;
use crate::networking::{build_request, resolve_or_error, SendError};
use crate::pipeline::DataAccess;
use crate::variables::{
    folder_path_for, inherited_headers, request_auth, request_scope, with_inherited_headers,
};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Role};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

/// How many entries a [`WsLog`] keeps; the oldest go first.
pub const LOG_LIMIT: usize = 1000;

/// How long to wait for the server to answer our close frame.
const CLOSE_GRACE: std::time::Duration = std::time::Duration::from_secs(3);

/// Where a WebSocket request's connection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WsState {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    /// Disconnect was asked for; waiting for the server's close frame.
    Closing,
}

/// What a [`WsEntry`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WsDirection {
    /// A message Velvet sent.
    Sent,
    /// A message from the server.
    Received,
    /// Connected, disconnected and similar notes.
    Info,
    /// A failed connection or send.
    Error,
}

/// One line of a [`WsLog`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsEntry {
    /// Unique in the log, for keys and for expanding one entry.
    pub id: u64,
    pub direction: WsDirection,
    /// The message text. A binary message holds a hex dump of its start.
    pub text: String,
    pub binary: bool,
    /// The message's size in bytes (0 for notes).
    pub size: usize,
    /// When it happened, in milliseconds since 1970.
    pub at_ms: u64,
}

/// The live side of a WebSocket request, kept on [`RequestState::ws_log`]
/// while the app runs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WsLog {
    pub state: WsState,
    pub entries: Vec<WsEntry>,
    /// The server's answer to the last handshake (`101`, or the status it
    /// refused with), for the Headers view.
    pub handshake: Option<ResponseData>,
    /// When the current connection opened, in milliseconds since 1970.
    pub connected_at: Option<u64>,
    next_id: u64,
}

impl WsLog {
    /// Adds an entry stamped with the current time, dropping the oldest
    /// past [`LOG_LIMIT`].
    pub fn push(&mut self, direction: WsDirection, text: String, binary: bool, size: usize) {
        self.next_id += 1;
        self.entries.push(WsEntry {
            id: self.next_id,
            direction,
            text,
            binary,
            size,
            at_ms: now_ms(),
        });
        if self.entries.len() > LOG_LIMIT {
            let extra = self.entries.len() - LOG_LIMIT;
            self.entries.drain(..extra);
        }
    }

    /// Applies something the connection reported.
    pub fn apply(&mut self, event: WsEvent) {
        match event {
            WsEvent::Sent(message) => {
                let (text, binary, size) = describe(&message);
                self.push(WsDirection::Sent, text, binary, size);
            }
            WsEvent::Received(message) => {
                let (text, binary, size) = describe(&message);
                self.push(WsDirection::Received, text, binary, size);
            }
            WsEvent::Closed {
                code,
                reason,
                by_server,
            } => {
                self.state = WsState::Disconnected;
                self.connected_at = None;
                let who = if by_server { "the server" } else { "Velvet" };
                let mut text = format!("Disconnected by {who}");
                if let Some(code) = code {
                    text.push_str(&format!(" (code {code}"));
                    if !reason.is_empty() {
                        text.push_str(&format!(": {reason}"));
                    }
                    text.push(')');
                }
                self.push(WsDirection::Info, text, false, 0);
            }
            WsEvent::Failed(message) => {
                self.state = WsState::Disconnected;
                self.connected_at = None;
                self.push(WsDirection::Error, message, false, 0);
            }
        }
    }

    pub fn is_open(&self) -> bool {
        matches!(self.state, WsState::Connected)
    }

    /// Connecting, connected or closing: anything but disconnected.
    pub fn is_active(&self) -> bool {
        self.state != WsState::Disconnected
    }

    /// Messages sent and received, leaving out the notes.
    pub fn message_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| matches!(e.direction, WsDirection::Sent | WsDirection::Received))
            .count()
    }
}

/// What a running connection reports, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum WsEvent {
    Sent(Message),
    Received(Message),
    /// The connection closed: `code` and `reason` from the close frame, if
    /// there was one.
    Closed {
        code: Option<u16>,
        reason: String,
        by_server: bool,
    },
    /// The connection broke, or a message could not be sent.
    Failed(String),
}

/// What the app asks of a running connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsCommand {
    /// Send a text message (variables already filled in).
    Send(String),
    /// Close the connection normally.
    Close,
}

/// How many bytes of a binary message the log shows, as hex.
const BINARY_PREVIEW: usize = 256;

/// A message as the log shows it: its text, whether it is binary, and its
/// size in bytes.
fn describe(message: &Message) -> (String, bool, usize) {
    match message {
        Message::Text(text) => (text.to_string(), false, text.len()),
        Message::Binary(bytes) => {
            let mut hex: Vec<String> = bytes
                .iter()
                .take(BINARY_PREVIEW)
                .map(|b| format!("{b:02x}"))
                .collect();
            if bytes.len() > BINARY_PREVIEW {
                hex.push("…".to_string());
            }
            (hex.join(" "), true, bytes.len())
        }
        other => (String::new(), false, other.len()),
    }
}

/// Milliseconds since 1970, for [`WsEntry::at_ms`].
pub fn now_ms() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

/// The URL a handshake is sent to: `ws://` becomes `http://` and `wss://`
/// becomes `https://` (any case). Other URLs are left as they are, so an
/// `https://` URL works too.
pub fn handshake_url(url: &str) -> String {
    // On bytes: the host may start with a multi-byte character.
    let starts = |prefix: &str| {
        url.as_bytes()
            .get(..prefix.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(prefix.as_bytes()))
    };
    if starts("wss://") {
        format!("https://{}", &url[6..])
    } else if starts("ws://") {
        format!("http://{}", &url[5..])
    } else {
        url.to_string()
    }
}

/// An open connection, before [`run_session`] takes it over.
pub struct WsConnection {
    /// The server's `101 Switching Protocols` answer.
    pub handshake: ResponseData,
    stream: WebSocketStream<reqwest::Upgraded>,
}

impl std::fmt::Debug for WsConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WsConnection")
            .field("handshake", &self.handshake)
            .finish_non_exhaustive()
    }
}

/// Why a connection could not be opened.
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectError {
    pub message: String,
    /// The server's answer, when it answered but didn't switch protocols.
    /// Boxed: a response is large, and this is the error of every connect.
    pub response: Option<Box<ResponseData>>,
}

impl From<SendError> for ConnectError {
    fn from(err: SendError) -> Self {
        let message = err.to_string().replacen("Request failed: ", "", 1);
        Self {
            message: format!("Could not connect: {message}"),
            response: None,
        }
    }
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConnectError {}

/// Opens a WebSocket connection for `req`, with `{{variables}}` from
/// `scope`. `req` should already have its inherited auth and headers (see
/// [`connect_request`]).
pub async fn connect(
    clients: &Clients,
    req: &RequestState,
    scope: Option<&Environment>,
) -> Result<WsConnection, ConnectError> {
    let mut handshake = req.clone();
    handshake.kind = crate::models::RequestKind::WebSocket;
    handshake.method = crate::models::HttpMethod::GET;
    handshake.body.body_type = BodyType::None;
    // The upgrade is an HTTP/1.1 feature.
    handshake.settings.http1_only = true;
    let key = generate_key();
    let builder = build_request(clients, &handshake, scope)
        .await?
        .header(reqwest::header::CONNECTION, "Upgrade")
        .header(reqwest::header::UPGRADE, "websocket")
        .header(reqwest::header::SEC_WEBSOCKET_VERSION, "13")
        .header(reqwest::header::SEC_WEBSOCKET_KEY, &key);

    let start = web_time::Instant::now();
    let response = builder.send().await.map_err(|err| ConnectError {
        message: format!("Could not connect: {}", error_chain(&err)),
        response: None,
    })?;
    let time_ms = start.elapsed().as_millis() as u64;
    let status = response.status();
    let headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.to_string(),
                String::from_utf8_lossy(value.as_bytes()).into_owned(),
            )
        })
        .collect();
    let accept = response
        .headers()
        .get(reqwest::header::SEC_WEBSOCKET_ACCEPT)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let mut answer = ResponseData {
        status: status.as_u16(),
        status_text: status.canonical_reason().unwrap_or("Unknown").to_string(),
        time_ms,
        headers_ms: time_ms,
        http_version: format!("{:?}", response.version()),
        headers,
        serial: ResponseData::next_serial(),
        ..ResponseData::default()
    };

    if status != reqwest::StatusCode::SWITCHING_PROTOCOLS {
        // The body often says why (a 401's message, a 404 page).
        let content_type = answer
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        let body = response.text().await.unwrap_or_default();
        answer.size_bytes = body.len();
        answer.content_type = content_type;
        answer.body = body;
        return Err(ConnectError {
            message: format!(
                "Could not connect: the server answered {} {} instead of switching to WebSocket.",
                answer.status, answer.status_text
            ),
            response: Some(Box::new(answer)),
        });
    }
    if accept.as_deref() != Some(derive_accept_key(key.as_bytes()).as_str()) {
        return Err(ConnectError {
            message: "Could not connect: the server's Sec-WebSocket-Accept header doesn't match the key Velvet sent, so it isn't a WebSocket server.".to_string(),
            response: Some(Box::new(answer)),
        });
    }
    let upgraded = response.upgrade().await.map_err(|err| ConnectError {
        message: format!("Could not connect: {}", error_chain(&err)),
        response: Some(Box::new(answer.clone())),
    })?;
    let stream = WebSocketStream::from_raw_socket(upgraded, Role::Client, None).await;
    Ok(WsConnection {
        handshake: answer,
        stream,
    })
}

/// `err` and its causes, like the HTTP errors (a TLS or DNS failure says
/// what went wrong).
fn error_chain(err: &dyn std::error::Error) -> String {
    let mut message = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        let text = cause.to_string();
        if !message.contains(&text) {
            message.push_str(": ");
            message.push_str(&text);
        }
        source = cause.source();
    }
    message
}

/// Connects `request` the way the app does: with the auth and headers it
/// inherits from its folders and its collection's variables. `saved_id`
/// is the saved request it came from (`None` for a draft). With `record`,
/// the attempt is added to the history, with the handshake as its
/// response. Scripts and captures don't run for WebSocket requests.
pub async fn connect_request(
    data: &impl DataAccess,
    clients: &Clients,
    request: RequestState,
    saved_id: Option<&str>,
    record: bool,
) -> Result<WsConnection, ConnectError> {
    let at = |d: &AppData| folder_path_for(d, saved_id);
    let mut req = request;
    data.read(|d| {
        let at = at(d);
        req.auth = request_auth(d, at.as_deref(), &req.auth);
        let own = std::mem::take(&mut req.headers);
        req.headers = with_inherited_headers(inherited_headers(d, at.as_deref()), own);
    });
    let scope = data.read(|d| request_scope(d, at(d).as_deref()));
    let result = connect(clients, &req, scope.as_ref()).await;
    if record {
        let response = match &result {
            Ok(conn) => conn.handshake.clone(),
            Err(err) => err
                .response
                .as_deref()
                .cloned()
                .unwrap_or_else(|| ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: err.message.clone(),
                    ..ResponseData::default()
                }),
        };
        let mut entry = req;
        entry.ws_log = WsLog::default();
        data.write(|d| record_history(&mut d.history, entry, response));
    }
    result
}

/// Fills in the `{{variables}}` of a message to send, from the request's
/// scope (see [`crate::variables::request_scope`]).
pub fn resolve_message(text: &str, scope: Option<&Environment>) -> Result<String, String> {
    resolve_or_error(text, scope).map_err(|err| {
        format!(
            "Not sent: {}",
            err.to_string().replacen("Request failed: ", "", 1)
        )
    })
}

/// Runs an open connection until it closes: sends what `commands` asks
/// for and reports every message and the close through `on_event`.
/// Dropping the sender of `commands` closes the connection normally.
pub async fn run_session(
    connection: WsConnection,
    mut commands: mpsc::UnboundedReceiver<WsCommand>,
    mut on_event: impl FnMut(WsEvent),
) {
    let (mut sink, mut source) = connection.stream.split();
    loop {
        tokio::select! {
            command = commands.recv() => match command {
                Some(WsCommand::Send(text)) => {
                    let message = Message::text(text);
                    match sink.send(message.clone()).await {
                        Ok(()) => on_event(WsEvent::Sent(message)),
                        Err(err) => {
                            on_event(WsEvent::Failed(format!("Could not send: {err}")));
                            return;
                        }
                    }
                }
                Some(WsCommand::Close) | None => {
                    let frame = CloseFrame {
                        code: CloseCode::Normal,
                        reason: "".into(),
                    };
                    if sink.send(Message::Close(Some(frame))).await.is_ok() {
                        // Wait (briefly) for the server's close frame, reporting
                        // what arrives before it.
                        let _ = tokio::time::timeout(CLOSE_GRACE, async {
                            while let Some(Ok(message)) = source.next().await {
                                match message {
                                    Message::Text(_) | Message::Binary(_) => {
                                        on_event(WsEvent::Received(message))
                                    }
                                    Message::Close(_) => break,
                                    _ => {}
                                }
                            }
                        })
                        .await;
                    }
                    on_event(WsEvent::Closed {
                        code: Some(1000),
                        reason: String::new(),
                        by_server: false,
                    });
                    return;
                }
            },
            message = source.next() => match message {
                Some(Ok(message @ (Message::Text(_) | Message::Binary(_)))) => {
                    on_event(WsEvent::Received(message));
                }
                // Pings are answered by tungstenite.
                Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {}
                Some(Ok(Message::Close(frame))) => {
                    // Let tungstenite send its reply to the close.
                    let _ = sink.flush().await;
                    on_event(WsEvent::Closed {
                        code: frame.as_ref().map(|f| u16::from(f.code)),
                        reason: frame.map(|f| f.reason.to_string()).unwrap_or_default(),
                        by_server: true,
                    });
                    return;
                }
                Some(Err(err)) => {
                    on_event(WsEvent::Failed(format!("Connection lost: {err}")));
                    return;
                }
                None => {
                    on_event(WsEvent::Closed {
                        code: None,
                        reason: String::new(),
                        by_server: true,
                    });
                    return;
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AuthConfig, AuthType, EnvVariable, KeyValue};
    use tokio::net::TcpListener;

    /// A local echo server: it accepts one connection, checks the
    /// handshake with `check`, echoes text back in upper case, and closes
    /// with code 4000 when it receives "bye".
    #[allow(clippy::result_large_err)]
    async fn echo_server(
        check: impl Fn(&tokio_tungstenite::tungstenite::handshake::server::Request)
            + Send
            + Unpin
            + 'static,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let callback =
                move |req: &tokio_tungstenite::tungstenite::handshake::server::Request, res| {
                    check(req);
                    Ok(res)
                };
            let mut ws = tokio_tungstenite::accept_hdr_async(socket, callback)
                .await
                .unwrap();
            while let Some(Ok(message)) = ws.next().await {
                if let Message::Text(text) = message {
                    if text.as_str() == "bye" {
                        ws.send(Message::Close(Some(CloseFrame {
                            code: CloseCode::Library(4000),
                            reason: "see you".into(),
                        })))
                        .await
                        .unwrap();
                        // Wait for the client's reply to the close.
                        while ws.next().await.is_some() {}
                        return;
                    }
                    ws.send(Message::text(text.to_uppercase())).await.unwrap();
                }
            }
        });
        format!("ws://{addr}/socket")
    }

    fn env(vars: &[(&str, &str)]) -> Environment {
        let mut env = Environment::new("test");
        env.variables = vars.iter().map(|(k, v)| EnvVariable::new(*k, *v)).collect();
        env
    }

    #[test]
    fn handshake_urls_use_http_schemes() {
        assert_eq!(handshake_url("ws://a.b/c?d=1"), "http://a.b/c?d=1");
        assert_eq!(handshake_url("wss://a.b"), "https://a.b");
        assert_eq!(handshake_url("WSS://a.b"), "https://a.b");
        assert_eq!(handshake_url("https://a.b"), "https://a.b");
        assert_eq!(
            handshake_url("ws://münchen.example/s"),
            "http://münchen.example/s"
        );
        assert_eq!(handshake_url("ws"), "ws");
    }

    #[tokio::test]
    async fn connects_sends_receives_and_closes() {
        let url = echo_server(|req| {
            assert_eq!(req.uri().path(), "/socket");
            assert_eq!(req.uri().query(), Some("room=lobby"));
            assert_eq!(req.headers()["x-team"], "velvet");
            assert_eq!(req.headers()["authorization"], "Bearer s3cret");
        })
        .await;
        let mut req = RequestState::websocket();
        req.url = "{{base}}".to_string();
        req.params = vec![KeyValue::new("room", "lobby")];
        req.headers = vec![KeyValue::new("X-Team", "velvet")];
        req.auth = AuthConfig {
            auth_type: AuthType::Bearer,
            bearer_token: "{{token}}".into(),
            ..AuthConfig::default()
        };
        let scope = env(&[("base", &url), ("token", "s3cret")]);
        let clients = Clients::default();
        let conn = connect(&clients, &req, Some(&scope)).await.unwrap();
        assert_eq!(conn.handshake.status, 101);

        let (tx, rx) = mpsc::unbounded_channel();
        tx.send(WsCommand::Send("hello".into())).unwrap();
        tx.send(WsCommand::Send("bye".into())).unwrap();
        let mut log = WsLog::default();
        run_session(conn, rx, |event| log.apply(event)).await;

        let lines: Vec<(WsDirection, &str)> = log
            .entries
            .iter()
            .map(|e| (e.direction, e.text.as_str()))
            .collect();
        assert_eq!(
            lines,
            vec![
                (WsDirection::Sent, "hello"),
                (WsDirection::Sent, "bye"),
                (WsDirection::Received, "HELLO"),
                (
                    WsDirection::Info,
                    "Disconnected by the server (code 4000: see you)"
                ),
            ]
        );
        assert_eq!(log.state, WsState::Disconnected);
        assert_eq!(log.message_count(), 3);
    }

    #[tokio::test]
    async fn dropping_the_commands_closes_normally() {
        let url = echo_server(|_| {}).await;
        let mut req = RequestState::websocket();
        req.url = url;
        let conn = connect(&Clients::default(), &req, None).await.unwrap();
        let (tx, rx) = mpsc::unbounded_channel();
        drop(tx);
        let mut log = WsLog::default();
        run_session(conn, rx, |event| log.apply(event)).await;
        assert_eq!(
            log.entries.last().unwrap().text,
            "Disconnected by Velvet (code 1000)"
        );
    }

    #[tokio::test]
    async fn a_plain_http_server_is_refused_with_its_answer() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = socket.read(&mut buf).await;
            let body = "no sockets here";
            let reply = format!(
                "HTTP/1.1 404 Not Found\r\ncontent-type: text/plain\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
        });
        let mut req = RequestState::websocket();
        req.url = format!("ws://{addr}/");
        let err = connect(&Clients::default(), &req, None).await.unwrap_err();
        assert!(err.message.contains("404 Not Found"), "{}", err.message);
        let response = err.response.unwrap();
        assert_eq!(response.status, 404);
        assert_eq!(response.body, "no sockets here");
    }

    #[tokio::test]
    async fn missing_variables_stop_the_connection() {
        let mut req = RequestState::websocket();
        req.url = "{{nowhere}}/socket".into();
        let err = connect(&Clients::default(), &req, None).await.unwrap_err();
        assert!(err.message.contains("nowhere"), "{}", err.message);
        assert!(err.response.is_none());
    }

    #[test]
    fn messages_get_their_variables() {
        let scope = env(&[("user", "ada")]);
        assert_eq!(
            resolve_message(r#"{"hi": "{{user}}"}"#, Some(&scope)).unwrap(),
            r#"{"hi": "ada"}"#
        );
        assert!(resolve_message("{{nope}}", Some(&scope))
            .unwrap_err()
            .contains("nope"));
    }

    #[test]
    fn the_log_keeps_the_newest_entries() {
        let mut log = WsLog::default();
        for i in 0..LOG_LIMIT + 5 {
            log.push(WsDirection::Received, i.to_string(), false, 1);
        }
        assert_eq!(log.entries.len(), LOG_LIMIT);
        assert_eq!(log.entries[0].text, "5");
    }

    #[test]
    fn a_workspace_put_aside_forgets_its_connections() {
        let mut req = RequestState::websocket();
        req.ws_log.state = WsState::Connected;
        req.ws_log
            .push(WsDirection::Received, "hi".into(), false, 2);
        let tabs = vec![crate::models::Tab::new(1, req, None)];
        let kept = crate::models::strip_responses(&tabs);
        assert_eq!(kept[0].request.ws_log, WsLog::default());
    }

    #[test]
    fn binary_messages_show_as_hex() {
        let (text, binary, size) = describe(&Message::binary(vec![0u8, 255, 16]));
        assert_eq!((text.as_str(), binary, size), ("00 ff 10", true, 3));
    }

    #[test]
    fn websocket_requests_round_trip_through_json() {
        let mut req = RequestState::websocket();
        req.websocket.message = "ping".into();
        let json = serde_json::to_string(&req).unwrap();
        assert!(json.contains(r#""kind":"websocket""#), "{json}");
        let back: RequestState = serde_json::from_str(&json).unwrap();
        assert!(back.is_websocket());
        assert_eq!(back.websocket.message, "ping");
        // HTTP requests don't write the kind.
        let http =
            serde_json::to_string(&RequestState::new(crate::models::HttpMethod::GET)).unwrap();
        assert!(!http.contains("kind"), "{http}");
    }
}
