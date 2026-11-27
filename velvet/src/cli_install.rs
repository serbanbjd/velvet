//! "Install Command Line Tool": puts the `velvet-cli` that ships inside the
//! app on the user's PATH, so agents and scripts can use it without cargo.
//! The link points into the app bundle, so updating Velvet updates the CLI.

use std::path::PathBuf;

pub const CLI_NAME: &str = "velvet-cli";

/// The `velvet-cli` bundled next to the app's own executable, if this build
/// has one (release bundles do; `dx serve` builds don't).
pub fn bundled_cli() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let cli = exe.parent()?.join(if cfg!(windows) {
        "velvet-cli.exe"
    } else {
        CLI_NAME
    });
    cli.is_file().then_some(cli)
}

/// Links the bundled CLI onto the PATH. Returns a message for the user on
/// success. Blocking: on macOS it waits for the administrator prompt.
pub fn install() -> Result<String, String> {
    let cli = bundled_cli().ok_or_else(|| {
        format!(
            "This build of Velvet doesn't include {CLI_NAME}. Install it with:\n\ncargo install --git https://github.com/serbanbjd/velvet velvet-cli"
        )
    })?;
    install_link(&cli)
}

#[cfg(target_os = "macos")]
fn install_link(cli: &std::path::Path) -> Result<String, String> {
    // /usr/local/bin is on the default PATH but owned by root, so ask for an
    // administrator password, like other apps that install a command.
    let target = format!("/usr/local/bin/{CLI_NAME}");
    let command = format!(
        "mkdir -p /usr/local/bin && ln -sf {} {}",
        shell_quote(&cli.to_string_lossy()),
        shell_quote(&target)
    );
    let script = format!(
        "do shell script \"{}\" with administrator privileges",
        command.replace('\\', "\\\\").replace('"', "\\\"")
    );
    let output = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
        .map_err(|err| format!("Could not run osascript: {err}"))?;
    if output.status.success() {
        Ok(format!(
            "Installed {CLI_NAME} at {target}. Open a new terminal and run `{CLI_NAME} --help`."
        ))
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("-128") {
            Err("Installation cancelled.".to_string())
        } else {
            Err(format!("Could not install {CLI_NAME}: {}", stderr.trim()))
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn install_link(cli: &std::path::Path) -> Result<String, String> {
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    let dir = PathBuf::from(home).join(".local/bin");
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let target = dir.join(CLI_NAME);
    let _ = std::fs::remove_file(&target);
    std::os::unix::fs::symlink(cli, &target).map_err(|err| err.to_string())?;
    Ok(format!(
        "Installed {CLI_NAME} at {}. Make sure ~/.local/bin is on your PATH.",
        target.display()
    ))
}

#[cfg(windows)]
fn install_link(cli: &std::path::Path) -> Result<String, String> {
    Ok(format!(
        "{CLI_NAME} is at {}. Add that folder to your PATH to use it from a terminal.",
        cli.display()
    ))
}

#[cfg(target_os = "macos")]
fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}
