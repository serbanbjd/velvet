//! OAuth 2.0 Authorization Code grant with PKCE (RFC 6749 §4.1, RFC 7636).
//!
//! [`authorize`] opens the provider's login page in the browser and waits
//! for it to redirect back to a one-shot listener on `127.0.0.1`. The code it
//! receives is exchanged for tokens, which are kept in memory until Velvet
//! quits. Sending a request uses the stored access token and refreshes it
//! with the refresh token when it has expired.

use crate::models::{AuthConfig, ClientAuthMethod, Environment};
use crate::resolver::resolve_variables;
use base64::Engine as _;
use once_cell::sync::Lazy;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use web_time::{Duration, Instant};

/// How long [`authorize`] waits for the browser to come back.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

/// Tokens are refreshed this long before they expire, so a request doesn't
/// go out with a token that expires in flight.
const EXPIRY_MARGIN: Duration = Duration::from_secs(30);

/// Authorization Code settings after `{{variable}}` interpolation. Its
/// identifying fields key the token store, so changing them needs a new login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthCodeSettings {
    pub auth_url: String,
    pub token_url: String,
    pub client_id: String,
    pub client_secret: String,
    pub scope: String,
    pub audience: String,
    pub secret_in_body: bool,
}

impl AuthCodeSettings {
    pub fn resolve(auth: &AuthConfig, env: Option<&Environment>) -> Result<Self, String> {
        let resolve = |value: &str| {
            let resolved = resolve_variables(value.trim(), env).map_err(|missing| {
                format!(
                    "the following variables are not defined: {}",
                    missing.join(", ")
                )
            })?;
            if crate::secrets::is_unresolved(&resolved) {
                return Err(crate::secrets::MISSING_SECRET_MESSAGE.to_string());
            }
            Ok(resolved)
        };
        let settings = Self {
            auth_url: resolve(&auth.ac_auth_url)?,
            token_url: resolve(&auth.cc_token_url)?,
            client_id: resolve(&auth.cc_client_id)?,
            client_secret: resolve(&auth.cc_client_secret)?,
            scope: resolve(&auth.cc_scope)?,
            audience: resolve(&auth.cc_audience)?,
            secret_in_body: auth.cc_client_auth == ClientAuthMethod::Body,
        };
        for (label, url) in [
            ("authorization URL", &settings.auth_url),
            ("token URL", &settings.token_url),
        ] {
            if url.is_empty() {
                return Err(format!("the {label} is empty"));
            }
            if !url.contains("://") {
                return Err(format!(
                    "the {label} '{url}' has no protocol (e.g. https://)"
                ));
            }
        }
        if settings.client_id.is_empty() {
            return Err("the client ID is empty".to_string());
        }
        Ok(settings)
    }

    /// Identifies the token these settings log in to.
    pub fn key(&self) -> String {
        [
            &self.auth_url,
            &self.token_url,
            &self.client_id,
            &self.scope,
            &self.audience,
        ]
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join("\n")
    }

    /// Adds the client credentials to a token request: HTTP Basic when there
    /// is a secret and it isn't meant for the body, otherwise form fields.
    fn authenticate(
        &self,
        request: reqwest::RequestBuilder,
        form: &mut Vec<(&'static str, String)>,
    ) -> reqwest::RequestBuilder {
        if !self.client_secret.is_empty() && !self.secret_in_body {
            return request.basic_auth(&self.client_id, Some(&self.client_secret));
        }
        form.push(("client_id", self.client_id.clone()));
        if !self.client_secret.is_empty() {
            form.push(("client_secret", self.client_secret.clone()));
        }
        request
    }
}

#[derive(Debug, Clone)]
struct StoredToken {
    access_token: String,
    refresh_token: Option<String>,
    /// `None` when the server didn't say when it expires.
    expires_at: Option<Instant>,
}

static TOKENS: Lazy<Mutex<HashMap<String, StoredToken>>> = Lazy::new(Default::default);

/// What the Auth tab shows about the stored token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenStatus {
    None,
    /// Usable; `expires_in` is `None` when the server didn't say.
    Valid {
        expires_in: Option<Duration>,
    },
    /// Expired, but a refresh token will renew it on the next send.
    Refreshable,
    Expired,
}

pub fn token_status(settings: &AuthCodeSettings) -> TokenStatus {
    let tokens = TOKENS.lock().unwrap_or_else(|e| e.into_inner());
    match tokens.get(&settings.key()) {
        None => TokenStatus::None,
        Some(token) => match token.expires_at {
            None => TokenStatus::Valid { expires_in: None },
            Some(at) if Instant::now() < at => TokenStatus::Valid {
                expires_in: Some(at - Instant::now()),
            },
            Some(_) if token.refresh_token.is_some() => TokenStatus::Refreshable,
            Some(_) => TokenStatus::Expired,
        },
    }
}

/// Forgets the stored token for these settings.
pub fn clear_token(settings: &AuthCodeSettings) {
    TOKENS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&settings.key());
}

/// The access token to send: the stored one, refreshed first if it has
/// expired and there is a refresh token.
pub async fn access_token(
    client: &reqwest::Client,
    settings: &AuthCodeSettings,
) -> Result<String, String> {
    let stored = TOKENS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&settings.key())
        .cloned();
    let Some(stored) = stored else {
        return Err("no access token yet. Use Get token in the Auth tab to log in".to_string());
    };
    if stored.expires_at.is_none_or(|at| Instant::now() < at) {
        return Ok(stored.access_token);
    }
    let Some(refresh_token) = stored.refresh_token else {
        return Err("the access token has expired. Use Get token in the Auth tab".to_string());
    };
    let mut form = vec![
        ("grant_type", "refresh_token".to_string()),
        ("refresh_token", refresh_token.clone()),
    ];
    if !settings.scope.is_empty() {
        form.push(("scope", settings.scope.clone()));
    }
    let mut token = request_token(client, settings, form)
        .await
        .map_err(|e| format!("could not refresh the access token: {e}"))?;
    // Servers may keep the old refresh token valid without sending it again.
    token.refresh_token.get_or_insert(refresh_token);
    let access = token.access_token.clone();
    store(settings, token);
    Ok(access)
}

fn store(settings: &AuthCodeSettings, token: StoredToken) {
    TOKENS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(settings.key(), token);
}

/// Runs the browser login: listens on a free loopback port, calls
/// `open_browser` with the authorization URL, waits for the redirect and
/// exchanges the code for tokens, which are then stored for sending. Fails
/// at once if the browser can't be opened.
pub async fn authorize(
    client: &reqwest::Client,
    settings: &AuthCodeSettings,
    open_browser: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("could not listen for the redirect: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let verifier = random_string(64);
    let state = random_string(24);
    let url = authorization_url(settings, &redirect_uri, &verifier, &state)?;
    open_browser(&url).map_err(|e| format!("could not open the browser: {e}"))?;

    let code = tokio::time::timeout(LOGIN_TIMEOUT, wait_for_code(&listener, &state))
        .await
        .map_err(|_| "timed out waiting for the browser login".to_string())??;

    let form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("code_verifier", verifier),
    ];
    let token = request_token(client, settings, form).await?;
    store(settings, token);
    Ok(())
}

/// The provider's login URL with the PKCE challenge (S256).
fn authorization_url(
    settings: &AuthCodeSettings,
    redirect_uri: &str,
    verifier: &str,
    state: &str,
) -> Result<String, String> {
    let mut url = reqwest::Url::parse(&settings.auth_url)
        .map_err(|e| format!("invalid authorization URL: {e}"))?;
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair("response_type", "code")
            .append_pair("client_id", &settings.client_id)
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("state", state)
            .append_pair("code_challenge", &code_challenge(verifier))
            .append_pair("code_challenge_method", "S256");
        if !settings.scope.is_empty() {
            query.append_pair("scope", &settings.scope);
        }
        if !settings.audience.is_empty() {
            query.append_pair("audience", &settings.audience);
        }
    }
    Ok(url.to_string())
}

/// `BASE64URL(SHA256(verifier))` without padding (RFC 7636 §4.2).
fn code_challenge(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Random characters from the RFC 7636 unreserved set.
fn random_string(len: usize) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    (0..len)
        .map(|_| CHARS[fastrand::usize(..CHARS.len())] as char)
        .collect()
}

/// Accepts connections until one brings `?code=` (or `?error=`) with the
/// expected state, answering each with a page the user can close.
async fn wait_for_code(
    listener: &tokio::net::TcpListener,
    expected_state: &str,
) -> Result<String, String> {
    loop {
        let (mut socket, _) = listener.accept().await.map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 8192];
        let n = socket.read(&mut buf).await.unwrap_or(0);
        let request = String::from_utf8_lossy(&buf[..n]);
        let outcome = parse_callback(&request, expected_state);
        let message = match &outcome {
            Some(Ok(_)) => "Logged in. You can close this tab and go back to Velvet.".to_string(),
            Some(Err(e)) => format!("Login failed: {e}"),
            None => "Waiting for the login to finish.".to_string(),
        };
        let page = format!(
            "<!doctype html><meta charset=utf-8><title>Velvet</title>\
             <p style=\"font:16px system-ui;margin:3em;text-align:center\">{}</p>",
            html_escape(&message)
        );
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            page.len(),
            page
        );
        let _ = socket.write_all(response.as_bytes()).await;
        let _ = socket.shutdown().await;
        if let Some(outcome) = outcome {
            return outcome;
        }
    }
}

/// Reads the redirect's request line. `None` for unrelated requests (a
/// browser's favicon fetch); otherwise the code or the provider's error.
fn parse_callback(request: &str, expected_state: &str) -> Option<Result<String, String>> {
    let target = request.lines().next()?.split_whitespace().nth(1)?;
    let url = reqwest::Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if url.path() != "/callback" {
        return None;
    }
    let param = |name: &str| {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    if let Some(error) = param("error") {
        let detail = param("error_description").unwrap_or_default();
        return Some(Err(format!("{error} {detail}").trim().to_string()));
    }
    if param("state").as_deref() != Some(expected_state) {
        return Some(Err(
            "the login response didn't match this request (state)".to_string()
        ));
    }
    Some(param("code").ok_or_else(|| "the login response has no code".to_string()))
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

async fn request_token(
    client: &reqwest::Client,
    settings: &AuthCodeSettings,
    mut form: Vec<(&'static str, String)>,
) -> Result<StoredToken, String> {
    let request = client
        .post(&settings.token_url)
        .header(reqwest::header::ACCEPT, "application/json");
    let request = settings.authenticate(request, &mut form);
    let response = request
        .form(&form)
        .send()
        .await
        .map_err(|e| format!("could not reach the token URL: {e}"))?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("the token URL returned {status}\n\n{body}"));
    }
    parse_token(&body).map_err(|e| format!("{e}\n\n{body}"))
}

fn parse_token(body: &str) -> Result<StoredToken, String> {
    let json: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("token response is not JSON: {e}"))?;
    let access_token = json["access_token"]
        .as_str()
        .filter(|t| !t.is_empty())
        .ok_or("token response has no 'access_token' field")?
        .to_string();
    let refresh_token = json["refresh_token"]
        .as_str()
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    // Some servers send expires_in as a string.
    let expires_in = json["expires_in"]
        .as_u64()
        .or_else(|| json["expires_in"].as_str().and_then(|s| s.parse().ok()));
    let expires_at = expires_in
        .map(|secs| Instant::now() + Duration::from_secs(secs).saturating_sub(EXPIRY_MARGIN));
    Ok(StoredToken {
        access_token,
        refresh_token,
        expires_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AuthType;

    fn settings(auth_url: &str, token_url: &str) -> AuthCodeSettings {
        AuthCodeSettings::resolve(
            &AuthConfig {
                auth_type: AuthType::AuthorizationCode,
                ac_auth_url: auth_url.into(),
                cc_token_url: token_url.into(),
                cc_client_id: "velvet".into(),
                cc_scope: "read write".into(),
                ..AuthConfig::default()
            },
            None,
        )
        .unwrap()
    }

    #[test]
    fn code_challenge_is_unpadded_base64url_sha256() {
        // Expected value from Python:
        // base64.urlsafe_b64encode(hashlib.sha256(v).digest()).rstrip(b"=")
        assert_eq!(
            code_challenge("dBjftJeZ4CVP-mJ92IZ1kmmrZsMEzvXvP1aaR3T2B3I"),
            "oziFv615InQC2USTBuJK29N8jcyuekmj-XOaJfSOYRc"
        );
        let verifier = random_string(64);
        assert_eq!(verifier.len(), 64);
        assert!(verifier
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b)));
    }

    #[test]
    fn authorization_url_keeps_existing_query_and_adds_pkce() {
        let s = settings(
            "https://id.example.com/authorize?prompt=login",
            "https://id/t",
        );
        let url = authorization_url(&s, "http://127.0.0.1:5000/callback", "v", "st").unwrap();
        let url = reqwest::Url::parse(&url).unwrap();
        let q: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(q["prompt"], "login");
        assert_eq!(q["response_type"], "code");
        assert_eq!(q["client_id"], "velvet");
        assert_eq!(q["redirect_uri"], "http://127.0.0.1:5000/callback");
        assert_eq!(q["state"], "st");
        assert_eq!(q["code_challenge"], code_challenge("v"));
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["scope"], "read write");
    }

    #[test]
    fn resolve_requires_urls_and_client_id() {
        let err = |auth: AuthConfig| AuthCodeSettings::resolve(&auth, None).unwrap_err();
        let base = AuthConfig {
            ac_auth_url: "https://a".into(),
            cc_token_url: "https://t".into(),
            cc_client_id: "id".into(),
            ..AuthConfig::default()
        };
        assert!(AuthCodeSettings::resolve(&base, None).is_ok());
        assert_eq!(
            err(AuthConfig {
                ac_auth_url: String::new(),
                ..base.clone()
            }),
            "the authorization URL is empty"
        );
        assert!(err(AuthConfig {
            cc_token_url: "token".into(),
            ..base.clone()
        })
        .contains("no protocol"));
        assert_eq!(
            err(AuthConfig {
                cc_client_id: "{{cid}}".into(),
                ..base
            }),
            "the following variables are not defined: cid"
        );
    }

    #[test]
    fn parse_callback_checks_state_and_reads_errors() {
        let req = |target: &str| format!("GET {target} HTTP/1.1\r\nHost: x\r\n\r\n");
        assert_eq!(
            parse_callback(&req("/callback?code=abc&state=s1"), "s1"),
            Some(Ok("abc".to_string()))
        );
        assert!(parse_callback(&req("/callback?code=abc&state=other"), "s1")
            .unwrap()
            .is_err());
        assert_eq!(
            parse_callback(
                &req("/callback?error=access_denied&error_description=User+said+no"),
                "s1"
            ),
            Some(Err("access_denied User said no".to_string()))
        );
        assert_eq!(parse_callback(&req("/favicon.ico"), "s1"), None);
    }

    /// The whole flow against a fake provider: the "browser" follows the
    /// authorization URL's redirect_uri, the token endpoint checks the PKCE
    /// verifier, and an expired token is refreshed on use.
    #[tokio::test(flavor = "multi_thread")]
    async fn login_exchange_and_refresh() {
        let token_server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let token_url = format!("http://{}/token", token_server.local_addr().unwrap());
        tokio::spawn(async move {
            let mut challenge_ok = None;
            for round in 0..2 {
                let (mut socket, _) = token_server.accept().await.unwrap();
                let mut buf = vec![0u8; 8192];
                let n = socket.read(&mut buf).await.unwrap();
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                let body = request.split("\r\n\r\n").nth(1).unwrap_or("");
                let form: HashMap<String, String> =
                    reqwest::Url::parse(&format!("http://x/?{body}"))
                        .unwrap()
                        .query_pairs()
                        .into_owned()
                        .collect();
                let reply = if round == 0 {
                    assert_eq!(form["grant_type"], "authorization_code");
                    assert_eq!(form["code"], "the-code");
                    assert_eq!(form["client_id"], "velvet");
                    challenge_ok = Some(form["code_verifier"].len() == 64);
                    // Already expired (expires_in below the margin).
                    r#"{"access_token":"first","refresh_token":"r1","expires_in":1}"#
                } else {
                    assert_eq!(form["grant_type"], "refresh_token");
                    assert_eq!(form["refresh_token"], "r1");
                    r#"{"access_token":"second","expires_in":3600}"#
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    reply.len(),
                    reply
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            }
            assert_eq!(challenge_ok, Some(true));
        });

        let s = settings("https://id.example.com/authorize", &token_url);
        let client = reqwest::Client::new();
        clear_token(&s);
        assert_eq!(token_status(&s), TokenStatus::None);
        assert!(access_token(&client, &s).await.is_err());

        authorize(&client, &s, |url| {
            let url = reqwest::Url::parse(url).unwrap();
            let q: HashMap<_, _> = url.query_pairs().into_owned().collect();
            let callback = format!("{}?code=the-code&state={}", q["redirect_uri"], q["state"]);
            tokio::spawn(async move {
                reqwest::get(callback).await.unwrap();
            });
            Ok(())
        })
        .await
        .unwrap();

        let failed = authorize(&client, &s, |_| Err("no browser".to_string())).await;
        assert_eq!(
            failed,
            Err("could not open the browser: no browser".to_string())
        );

        assert_eq!(token_status(&s), TokenStatus::Refreshable);
        assert_eq!(access_token(&client, &s).await.unwrap(), "second");
        assert!(matches!(
            token_status(&s),
            TokenStatus::Valid {
                expires_in: Some(_)
            }
        ));
        assert_eq!(access_token(&client, &s).await.unwrap(), "second");
    }
}
