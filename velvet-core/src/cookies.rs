//! The cookie jar requests share, one per workspace.
//!
//! `Set-Cookie` headers from responses are stored and sent back on later
//! requests to matching URLs, like a browser does, so logging in once keeps
//! a session for the requests after it. Each workspace has its own cookies;
//! switching workspaces switches jars. Cookies live in memory only and are
//! gone when Velvet quits.

use reqwest::header::HeaderValue;
use reqwest::Url;
use std::collections::HashMap;
use std::sync::RwLock;

type Store = cookie_store::CookieStore;

/// One stored cookie, for showing and removing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CookieInfo {
    pub domain: String,
    pub path: String,
    pub name: String,
    pub value: String,
    /// False for a session cookie (no `Expires` or `Max-Age`).
    pub persistent: bool,
}

#[derive(Default)]
struct Jars {
    active: String,
    by_workspace: HashMap<String, Store>,
}

impl Jars {
    fn active_mut(&mut self) -> &mut Store {
        let active = self.active.clone();
        self.by_workspace.entry(active).or_default()
    }
}

/// Cookie jars for all workspaces; requests use the active one. Give it to
/// `reqwest::ClientBuilder::cookie_provider`.
#[derive(Default)]
pub struct CookieJar {
    jars: RwLock<Jars>,
}

impl CookieJar {
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes `workspace_id`'s cookies the ones requests send and receive.
    pub fn set_workspace(&self, workspace_id: &str) {
        if let Ok(mut jars) = self.jars.write() {
            jars.active = workspace_id.to_string();
        }
    }

    /// The active workspace's unexpired cookies, sorted by domain, path and
    /// name.
    pub fn list(&self) -> Vec<CookieInfo> {
        let Ok(jars) = self.jars.read() else {
            return Vec::new();
        };
        let Some(store) = jars.by_workspace.get(&jars.active) else {
            return Vec::new();
        };
        let mut cookies: Vec<CookieInfo> = store
            .iter_unexpired()
            .map(|c| CookieInfo {
                domain: c
                    .domain
                    .as_cow()
                    .map(|d| d.into_owned())
                    .unwrap_or_default(),
                path: String::from(&c.path),
                name: c.name().to_string(),
                value: c.value().to_string(),
                persistent: c.is_persistent(),
            })
            .collect();
        cookies.sort_by(|a, b| (&a.domain, &a.path, &a.name).cmp(&(&b.domain, &b.path, &b.name)));
        cookies
    }

    /// Removes one cookie from the active workspace.
    pub fn remove(&self, cookie: &CookieInfo) {
        if let Ok(mut jars) = self.jars.write() {
            jars.active_mut()
                .remove(&cookie.domain, &cookie.path, &cookie.name);
        }
    }

    /// Removes every cookie in the active workspace.
    pub fn clear(&self) {
        if let Ok(mut jars) = self.jars.write() {
            jars.active_mut().clear();
        }
    }
}

impl reqwest::cookie::CookieStore for CookieJar {
    fn set_cookies(&self, cookie_headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
        let cookies = cookie_headers.filter_map(|value| {
            let text = value.to_str().ok()?;
            cookie::Cookie::parse(text.to_string()).ok()
        });
        if let Ok(mut jars) = self.jars.write() {
            jars.active_mut().store_response_cookies(cookies, url);
        }
    }

    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        let jars = self.jars.read().ok()?;
        let store = jars.by_workspace.get(&jars.active)?;
        let header = store
            .get_request_values(url)
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ");
        if header.is_empty() {
            return None;
        }
        HeaderValue::from_str(&header).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::cookie::CookieStore as _;

    fn receive(jar: &CookieJar, url: &str, set_cookie: &[&str]) {
        let values: Vec<HeaderValue> = set_cookie
            .iter()
            .map(|v| HeaderValue::from_str(v).unwrap())
            .collect();
        jar.set_cookies(&mut values.iter(), &Url::parse(url).unwrap());
    }

    fn sent(jar: &CookieJar, url: &str) -> Option<String> {
        jar.cookies(&Url::parse(url).unwrap())
            .map(|v| v.to_str().unwrap().to_string())
    }

    #[test]
    fn stores_cookies_and_sends_them_back_to_matching_urls() {
        let jar = CookieJar::new();
        receive(
            &jar,
            "https://api.example.com/login",
            &["session=abc; Path=/", "theme=dark; Path=/settings"],
        );
        assert_eq!(
            sent(&jar, "https://api.example.com/users").as_deref(),
            Some("session=abc")
        );
        assert_eq!(sent(&jar, "https://other.example.org/"), None);
        assert_eq!(jar.list().len(), 2);
    }

    #[test]
    fn workspaces_have_separate_jars() {
        let jar = CookieJar::new();
        jar.set_workspace("a");
        receive(&jar, "https://api.example.com/", &["session=a"]);
        jar.set_workspace("b");
        assert_eq!(sent(&jar, "https://api.example.com/"), None);
        receive(&jar, "https://api.example.com/", &["session=b"]);
        jar.set_workspace("a");
        assert_eq!(
            sent(&jar, "https://api.example.com/").as_deref(),
            Some("session=a")
        );
    }

    #[test]
    fn remove_and_clear_affect_only_the_active_workspace() {
        let jar = CookieJar::new();
        jar.set_workspace("a");
        receive(&jar, "https://api.example.com/", &["one=1", "two=2"]);
        jar.set_workspace("b");
        receive(&jar, "https://api.example.com/", &["three=3"]);
        jar.clear();
        assert!(jar.list().is_empty());

        jar.set_workspace("a");
        let one = jar.list().into_iter().find(|c| c.name == "one").unwrap();
        assert_eq!(one.domain, "api.example.com");
        assert!(!one.persistent);
        jar.remove(&one);
        let names: Vec<String> = jar.list().into_iter().map(|c| c.name).collect();
        assert_eq!(names, vec!["two"]);
    }
}
