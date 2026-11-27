use std::process::Command;

/// Sets `VELVET_VERSION`, the version shown in the app. Releases are cut by
/// pushing `v*` tags, so a build of a tagged commit uses the tag; anything
/// else falls back to the version in Cargo.toml. CI can also pass
/// `VELVET_VERSION` explicitly.
fn main() {
    println!("cargo:rerun-if-env-changed=VELVET_VERSION");
    println!("cargo:rerun-if-changed=../.git/HEAD");
    println!("cargo:rerun-if-changed=../.git/refs/tags");

    let version = std::env::var("VELVET_VERSION")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(git_tag)
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());

    let version = version.trim().trim_start_matches('v');
    println!("cargo:rustc-env=VELVET_VERSION={version}");
}

/// The `v*` tag pointing at HEAD, if any.
fn git_tag() -> Option<String> {
    let output = Command::new("git")
        .args([
            "describe",
            "--tags",
            "--exact-match",
            "--match",
            "v*",
            "HEAD",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let tag = String::from_utf8(output.stdout).ok()?;
    Some(tag.trim().to_string()).filter(|t| !t.is_empty())
}
