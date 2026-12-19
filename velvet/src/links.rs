//! Outside links (contact email, issue tracker) and opening them with the
//! system's default handler, since the webview won't follow them itself.

use std::process::Command;

/// Where "Contact us" emails go. Forwarded by Cloudflare Email Routing.
pub const CONTACT_EMAIL: &str = "contact@velvetapp.dev";

/// A new GitHub issue with the bug report form filled in: version, system,
/// where Velvet came from and the last lines of the local error log. The
/// user sees and edits all of it before submitting; nothing is sent first.
pub fn bug_report_url() -> String {
    use crate::engine::channel::Channel;
    use crate::engine::diagnostics::{bug_report_url, os_name, recent, BugReport};
    let source = match Channel::current() {
        Channel::MicrosoftStore => Some("Microsoft Store"),
        Channel::MacAppStore => None,
        Channel::Direct if cfg!(debug_assertions) => Some("Built from source"),
        Channel::Direct => Some("Website download"),
    };
    bug_report_url(&BugReport {
        version: env!("VELVET_VERSION"),
        os: os_name(),
        source,
        recent_errors: &recent(15),
    })
}

/// The scripting reference (`docs/scripting.md`).
pub const SCRIPTING_DOCS_URL: &str =
    "https://github.com/serbanbjd/velvet/blob/main/docs/scripting.md";

pub fn contact_mailto() -> String {
    format!(
        "mailto:{CONTACT_EMAIL}?subject=Velvet%20v{}",
        env!("VELVET_VERSION")
    )
}

/// Opens a URL (https or mailto) in the default browser or mail app.
///
/// Links in collection docs come from imported files, so the URL never goes
/// through a shell: on Windows `cmd /C start` would treat `&`, `|` and the
/// like as command separators. `url.dll`'s handler takes the URL as one
/// argument and hands it to the default program.
pub fn open_external(url: &str) {
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let result = Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let result = Command::new("xdg-open").arg(url).spawn();
    if let Err(err) = result {
        eprintln!("Failed to open {url}: {err}");
    }
}
