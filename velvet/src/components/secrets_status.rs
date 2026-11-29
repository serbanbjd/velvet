use crate::engine::secrets::{self, Status};
use crate::icons::*;
use dioxus::prelude::*;

/// A line in the settings menu saying where secret values (tokens,
/// passwords, variables marked secret) are kept.
#[component]
pub fn SecretsStatus() -> Element {
    let (title, detail, warn) = match secrets::status() {
        Status::Keychain { missing: 0 } => (
            "Secrets in your keychain".to_string(),
            "Tokens, passwords and secret variables aren't written to the data file".to_string(),
            false,
        ),
        // Nothing has been stored yet, so whether the keychain works isn't
        // known: don't promise it.
        Status::Unused => (
            "Secrets go to your keychain".to_string(),
            "Velvet will keep tokens, passwords and secret variables there once you add some"
                .to_string(),
            false,
        ),
        Status::Keychain { missing } => (
            "Some secrets are missing".to_string(),
            format!(
                "{missing} secret value{} came from another computer's keychain and {} empty here",
                if missing == 1 { "" } else { "s" },
                if missing == 1 { "is" } else { "are" },
            ),
            true,
        ),
        Status::InFile { reason } => (
            "Secrets are saved in the data file".to_string(),
            format!("The system keychain couldn't be used: {reason}"),
            true,
        ),
        Status::Off => (
            "Secrets are saved in the data file".to_string(),
            "The keychain is turned off (VELVET_KEYCHAIN=off)".to_string(),
            true,
        ),
    };
    rsx! {
        div { class: "flex items-start gap-3 px-3 py-2 text-sm",
            if warn {
                AlertCircle { size: 16, class: "shrink-0 mt-0.5 text-amber-400" }
            } else {
                Lock { size: 16, class: "shrink-0 mt-0.5 text-slate-400" }
            }
            span { class: "flex-1 min-w-0 flex flex-col",
                span { class: "text-slate-100 font-medium", "{title}" }
                span { class: "text-xs text-slate-500 break-words", "{detail}" }
            }
        }
    }
}
