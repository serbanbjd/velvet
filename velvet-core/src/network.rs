//! App-wide network settings: a proxy, extra certificate authorities to
//! trust, and client certificates for mutual TLS. [`Clients`] holds the HTTP
//! clients built from them; requests pick theirs with [`Clients::for_url`].
//!
//! A reqwest client carries at most one client certificate, so every host
//! with its own certificate gets its own client. They all share the proxy,
//! the trusted authorities and the cookie jar.

use std::path::PathBuf;
use std::sync::Arc;

use reqwest::{Certificate, Client, ClientBuilder, Identity, NoProxy, Proxy, Url};
use serde::{Deserialize, Serialize};

use crate::cookies::CookieJar;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct NetworkSettings {
    /// Proxy for every request, like `http://proxy.corp:8080`. Credentials
    /// can go in the URL. Empty uses the `HTTPS_PROXY`, `HTTP_PROXY` and
    /// `NO_PROXY` environment variables.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub proxy: String,
    /// Hosts that skip `proxy`, separated by commas, in the `NO_PROXY`
    /// format (`localhost, .corp.internal, 10.0.0.0/8`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub no_proxy: String,
    /// PEM files with certificate authorities to trust on top of the
    /// built-in ones. A file may hold several certificates.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ca_certificates: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub client_certificates: Vec<ClientCertificate>,
    /// Seconds to wait for a connection, or for the next data from the
    /// server, before giving up. `None` uses [`DEFAULT_TIMEOUT_SECS`]; 0
    /// waits forever. A slow download that keeps sending never times out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
}

/// The timeout when the settings don't set one.
pub const DEFAULT_TIMEOUT_SECS: u64 = 30;

/// Sent with every request that doesn't set its own `User-Agent`. Some APIs
/// (GitHub's, for one) refuse requests without one.
pub const USER_AGENT: &str = concat!("Velvet/", env!("CARGO_PKG_VERSION"));

impl NetworkSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// How long to wait for the server, or `None` to wait forever.
    pub fn timeout(&self) -> Option<std::time::Duration> {
        match self.timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS) {
            0 => None,
            secs => Some(std::time::Duration::from_secs(secs)),
        }
    }
}

/// A client certificate sent to the hosts that match `host`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ClientCertificate {
    /// `api.corp.com`, `*.corp.com` (any subdomain), or either with a port
    /// (`api.corp.com:8443`) to match only that port.
    pub host: String,
    /// PEM file with the certificate, and its key unless `key` is set.
    pub certificate: String,
    /// PEM file with the private key. Empty when `certificate` holds it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
}

impl ClientCertificate {
    /// Whether requests to `url` use this certificate.
    pub fn matches(&self, url: &Url) -> bool {
        let Some(host) = url.host_str() else {
            return false;
        };
        let pattern = self.host.trim().to_ascii_lowercase();
        let (pattern_host, port) = match pattern.rsplit_once(':') {
            Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => {
                (h, p.parse::<u16>().ok())
            }
            _ => (pattern.as_str(), None),
        };
        if port.is_some() && port != url.port_or_known_default() {
            return false;
        }
        let host = host.to_ascii_lowercase();
        match pattern_host.strip_prefix("*.") {
            Some(domain) => host.ends_with(&format!(".{domain}")),
            None => !pattern_host.is_empty() && host == pattern_host,
        }
    }
}

/// The HTTP clients for the current [`NetworkSettings`].
#[derive(Clone, Default)]
pub struct Clients {
    default: Client,
    by_certificate: Vec<(ClientCertificate, Client)>,
    /// What the clients were built from, for a request whose own settings
    /// need a client of its own (see [`Clients::for_request`]).
    parts: Option<Arc<Parts>>,
    /// Set when the settings could not be applied: why nothing is sent
    /// (see [`Clients::refusing`]).
    refusal: Option<String>,
}

/// Everything a client is built from, checked once.
struct Parts {
    authorities: Vec<Certificate>,
    proxy: Option<Proxy>,
    timeout: Option<std::time::Duration>,
    cookies: Option<Arc<CookieJar>>,
    identities: Vec<(ClientCertificate, Identity)>,
    /// Clients built for requests with their own settings, by those
    /// settings and the client certificate used, so each keeps its
    /// connection pool from send to send.
    custom: std::sync::Mutex<std::collections::HashMap<(SendSettings, Option<usize>), Client>>,
}

impl Parts {
    fn builder(&self) -> ClientBuilder {
        let mut builder: ClientBuilder = Client::builder().user_agent(USER_AGENT);
        if let Some(timeout) = self.timeout {
            builder = builder.connect_timeout(timeout).read_timeout(timeout);
        }
        if let Some(jar) = &self.cookies {
            builder = builder.cookie_provider(jar.clone());
        }
        if let Some(proxy) = &self.proxy {
            builder = builder.proxy(proxy.clone());
        }
        if !self.authorities.is_empty() {
            builder = builder.tls_certs_merge(self.authorities.clone());
        }
        builder
    }

    /// Which client certificate goes with `url`, by position.
    fn identity_for(&self, url: &str) -> Option<usize> {
        let url = Url::parse(url).ok()?;
        self.identities
            .iter()
            .position(|(cert, _)| cert.matches(&url))
    }
}

/// How one request is sent, where it differs from the app's network
/// settings. The default sends like any other request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SendSettings {
    /// Follow `3xx` redirects (up to 10), as browsers do.
    pub follow_redirects: bool,
    /// Check the server's TLS certificate. Off accepts self-signed and
    /// expired certificates, for local servers.
    pub verify_tls: bool,
    /// Speak only HTTP/1.1, for servers whose HTTP/2 is broken.
    pub http1_only: bool,
    /// The request's own timeout. It replaces the network settings'
    /// connect and read timeouts, which could otherwise end a request
    /// before its longer timeout is up.
    pub timeout: Option<std::time::Duration>,
}

impl Default for SendSettings {
    fn default() -> Self {
        Self {
            follow_redirects: true,
            verify_tls: true,
            http1_only: false,
            timeout: None,
        }
    }
}

impl Clients {
    /// Builds the clients, or says which setting is wrong (a file that
    /// cannot be read, a proxy URL that does not parse, ...).
    pub fn build(
        settings: &NetworkSettings,
        cookies: Option<Arc<CookieJar>>,
    ) -> Result<Self, String> {
        let mut authorities = Vec::new();
        for path in settings
            .ca_certificates
            .iter()
            .filter(|p| !p.trim().is_empty())
        {
            let pem = read(path)?;
            let certs = Certificate::from_pem_bundle(&pem)
                .map_err(|e| format!("{path} is not a PEM certificate: {e}"))?;
            if certs.is_empty() {
                return Err(format!("{path} has no certificates in it"));
            }
            authorities.extend(certs);
        }
        let proxy = match settings.proxy.trim() {
            "" => None,
            url => Some(
                Proxy::all(url)
                    .map_err(|e| {
                        // Not the whole URL: it may hold a password.
                        let host = url.rsplit('@').next().unwrap_or_default();
                        format!("the proxy URL (…{host}) is not valid: {e}")
                    })?
                    .no_proxy(NoProxy::from_string(&settings.no_proxy)),
            ),
        };
        let mut identities = Vec::new();
        for cert in &settings.client_certificates {
            if cert.host.trim().is_empty() || cert.certificate.trim().is_empty() {
                continue;
            }
            let mut pem = read(&cert.certificate)?;
            if !cert.key.trim().is_empty() {
                pem.push(b'\n');
                pem.extend(read(&cert.key)?);
            }
            let identity = Identity::from_pem(&pem).map_err(|e| {
                format!(
                    "the client certificate for {} needs a PEM certificate and private key: {e}",
                    cert.host
                )
            })?;
            identities.push((cert.clone(), identity));
        }
        let parts = Parts {
            authorities,
            proxy,
            timeout: settings.timeout(),
            cookies,
            identities,
            custom: Default::default(),
        };
        let default = parts
            .builder()
            .build()
            .map_err(|e| format!("could not set up the HTTP client: {e}"))?;
        let mut by_certificate = Vec::new();
        for (cert, identity) in &parts.identities {
            let client = parts
                .builder()
                .identity(identity.clone())
                .build()
                .map_err(|e| format!("the client certificate for {}: {e}", cert.host))?;
            by_certificate.push((cert.clone(), client));
        }
        Ok(Self {
            default,
            by_certificate,
            parts: Some(Arc::new(parts)),
            refusal: None,
        })
    }

    /// The clients for settings that just came with loaded data (at launch,
    /// or from another data folder), or ones that send nothing when those
    /// settings can't be applied: there are no earlier clients of theirs to
    /// go on with.
    pub fn build_or_refuse(settings: &NetworkSettings, cookies: Option<Arc<CookieJar>>) -> Self {
        Self::build(settings, cookies).unwrap_or_else(|e| Self::refusing(&e))
    }

    /// Clients that send nothing, for network settings that could not be
    /// applied (`error` says why, as [`Clients::build`] reported it). Every
    /// request is refused with that reason. Falling back to default clients
    /// instead would send requests, credentials included, around the proxy
    /// the settings ask for.
    pub fn refusing(error: &str) -> Self {
        Self {
            refusal: Some(format!(
                "The network settings could not be applied, so nothing was sent: {error}. \
                 Fix them under Network in the settings menu."
            )),
            ..Default::default()
        }
    }

    /// Why these clients send nothing, if they don't (see
    /// [`Clients::refusing`]).
    pub fn refusal(&self) -> Option<&str> {
        self.refusal.as_deref()
    }

    /// The client to send a request to `url` with: the one with the first
    /// client certificate that matches it, or the default one.
    pub fn for_url(&self, url: &str) -> Result<&Client, String> {
        if let Some(reason) = &self.refusal {
            return Err(reason.clone());
        }
        Ok(Url::parse(url)
            .ok()
            .and_then(|url| {
                self.by_certificate
                    .iter()
                    .find(|(cert, _)| cert.matches(&url))
            })
            .map_or(&self.default, |(_, client)| client))
    }

    /// The client for a request to `url` with its own `settings`: the
    /// shared one when they're the defaults, otherwise one built for it.
    pub fn for_request(&self, url: &str, settings: &SendSettings) -> Result<Client, String> {
        let parts = match &self.parts {
            Some(parts) if *settings != SendSettings::default() => parts,
            _ => return self.for_url(url).cloned(),
        };
        let identity = parts.identity_for(url);
        let key = (*settings, identity);
        if let Some(client) = parts.custom.lock().ok().and_then(|c| c.get(&key).cloned()) {
            return Ok(client);
        }
        let mut builder = parts.builder();
        if let Some(i) = identity {
            builder = builder.identity(parts.identities[i].1.clone());
        }
        if !settings.follow_redirects {
            builder = builder.redirect(reqwest::redirect::Policy::none());
        }
        if !settings.verify_tls {
            builder = builder.tls_danger_accept_invalid_certs(true);
        }
        if settings.http1_only {
            builder = builder.http1_only();
        }
        if let Some(timeout) = settings.timeout {
            builder = builder.connect_timeout(timeout).read_timeout(timeout);
        }
        let client = builder
            .build()
            .map_err(|e| format!("could not set up the HTTP client: {e}"))?;
        if let Ok(mut custom) = parts.custom.lock() {
            custom.insert(key, client.clone());
        }
        Ok(client)
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    let full = expand_home(path.trim());
    std::fs::read(&full).map_err(|e| format!("could not read {path}: {e}"))
}

/// `~/x` is `x` in the home folder.
fn expand_home(path: &str) -> PathBuf {
    match path.strip_prefix("~/").or(path.strip_prefix("~\\")) {
        Some(rest) => directories::BaseDirs::new()
            .map(|dirs| dirs.home_dir().join(rest))
            .unwrap_or_else(|| PathBuf::from(path)),
        None => PathBuf::from(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cert(host: &str) -> ClientCertificate {
        ClientCertificate {
            host: host.into(),
            certificate: "c.pem".into(),
            key: String::new(),
        }
    }

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn hosts_match_exactly_by_wildcard_or_with_a_port() {
        assert!(cert("api.corp.com").matches(&url("https://API.corp.com/x")));
        assert!(!cert("api.corp.com").matches(&url("https://corp.com/x")));
        assert!(!cert("corp.com").matches(&url("https://evilcorp.com/")));
        assert!(cert("*.corp.com").matches(&url("https://a.b.corp.com/")));
        assert!(!cert("*.corp.com").matches(&url("https://corp.com/")));
        assert!(!cert("*.corp.com").matches(&url("https://evilcorp.com/")));
        assert!(cert("api.corp.com:8443").matches(&url("https://api.corp.com:8443/")));
        assert!(!cert("api.corp.com:8443").matches(&url("https://api.corp.com/")));
        assert!(cert("api.corp.com:443").matches(&url("https://api.corp.com/")));
        assert!(!cert("").matches(&url("https://api.corp.com/")));
    }

    #[test]
    fn bad_settings_say_what_is_wrong() {
        let missing = NetworkSettings {
            ca_certificates: vec!["/nonexistent/ca.pem".into()],
            ..NetworkSettings::default()
        };
        let err = Clients::build(&missing, None).err().unwrap();
        assert!(err.contains("/nonexistent/ca.pem"), "{err}");

        let proxy = NetworkSettings {
            proxy: "::not a url::".into(),
            ..NetworkSettings::default()
        };
        assert!(Clients::build(&proxy, None)
            .err()
            .unwrap()
            .contains("proxy"));

        assert!(Clients::build(&NetworkSettings::default(), None).is_ok());
    }

    #[test]
    fn settings_round_trip_and_default_to_nothing() {
        assert_eq!(
            serde_json::to_string(&NetworkSettings::default()).unwrap(),
            "{}"
        );
        let settings = NetworkSettings {
            proxy: "http://proxy:8080".into(),
            client_certificates: vec![cert("*.corp.com")],
            ..NetworkSettings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(
            serde_json::from_str::<NetworkSettings>(&json).unwrap(),
            settings
        );
    }
}
