//! Whether a newer Velvet has been released, from the latest GitHub
//! release. Only the version is asked for; nothing about the user is sent
//! beyond what any web request carries.

use serde::Deserialize;

/// GitHub's latest-release endpoint. Drafts and pre-releases aren't
/// "latest", so only real releases are offered.
pub const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/serbanbjd/velvet/releases/latest";

/// A release newer than the running app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    /// e.g. `0.11.0`
    pub version: String,
    /// The release page, with notes and downloads.
    pub url: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
}

/// The latest release if it's newer than `current` (e.g. `0.10.0`).
pub async fn check(client: &reqwest::Client, current: &str) -> Result<Option<Update>, String> {
    let response = client
        .get(LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("GitHub answered {}", response.status()));
    }
    let release: Release = response.json().await.map_err(|e| e.to_string())?;
    Ok(newer(&release.tag_name, current).map(|version| Update {
        version,
        url: release.html_url,
    }))
}

/// `tag` without its `v`, if it's a newer version than `current`.
pub fn newer(tag: &str, current: &str) -> Option<String> {
    let latest = tag.trim().trim_start_matches('v');
    match (parse(latest), parse(current.trim().trim_start_matches('v'))) {
        (Some(l), Some(c)) if l > c => Some(latest.to_string()),
        _ => None,
    }
}

/// `1.2.3` (anything after a `-` or `+` ignored) as numbers to compare.
fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let major = parts.next()??;
    let minor = parts.next().unwrap_or(Some(0))?;
    let patch = parts.next().unwrap_or(Some(0))?;
    Some((major, minor, patch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert_eq!(newer("v0.11.0", "0.10.0"), Some("0.11.0".into()));
        assert_eq!(newer("v0.10.1", "0.10.0"), Some("0.10.1".into()));
        assert_eq!(newer("v1.0.0", "0.10.9"), Some("1.0.0".into()));
        assert_eq!(newer("v0.10.0", "0.10.0"), None);
        assert_eq!(newer("v0.9.0", "0.10.0"), None);
        // 0.10 sorts after 0.9, not before.
        assert_eq!(newer("v0.10.0", "0.9.0"), Some("0.10.0".into()));
        assert_eq!(newer("nightly", "0.10.0"), None);
        assert_eq!(newer("v0.11.0", "0.11.0-dev"), None);
    }
}
