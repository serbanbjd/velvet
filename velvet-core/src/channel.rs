//! How this copy of Velvet was installed: downloaded from the website or
//! GitHub, or from an app store. Store builds are updated by the store and
//! run sandboxed (macOS) or packaged (Windows), so the app hides the things
//! that only make sense for a direct download: its own update check and
//! "Install Command Line Tool".

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// A `.dmg`, `.exe` installer or AppImage from the website or GitHub.
    Direct,
    /// The Mac App Store build, which runs in the App Sandbox.
    MacAppStore,
    /// The Microsoft Store (MSIX) package.
    MicrosoftStore,
}

impl Channel {
    /// The running app's channel.
    pub fn current() -> Self {
        let sandboxed = std::env::var_os("APP_SANDBOX_CONTAINER_ID").is_some();
        let exe = std::env::current_exe().ok();
        Self::detect(cfg!(target_os = "macos") && sandboxed, exe.as_deref())
    }

    fn detect(mac_sandboxed: bool, exe: Option<&Path>) -> Self {
        if mac_sandboxed {
            return Channel::MacAppStore;
        }
        // MSIX packages are installed under C:\Program Files\WindowsApps.
        let packaged = exe.is_some_and(|exe| {
            exe.components()
                .any(|part| part.as_os_str().eq_ignore_ascii_case("WindowsApps"))
        });
        if packaged {
            Channel::MicrosoftStore
        } else {
            Channel::Direct
        }
    }

    /// Where WebView2 should keep its profile in the Microsoft Store build:
    /// `%LOCALAPPDATA%\Packages\<family name>\LocalCache\WebView2`.
    ///
    /// Inside an MSIX package, writes to `%LOCALAPPDATA%` are redirected
    /// into the package's own folder, but the WebView2 browser processes
    /// don't always see that redirected copy, which leaves the window empty.
    /// The package's real folder is the same for every process. `None`
    /// outside the Store build, where the default works.
    pub fn store_webview_data_dir() -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?;
        let local_app_data = std::env::var_os("LOCALAPPDATA")?;
        webview_data_dir_for(&exe, Path::new(&local_app_data))
    }

    /// The store installs updates, so the app shouldn't look for them.
    pub fn store_managed(self) -> bool {
        self != Channel::Direct
    }
}

/// The package family name (`<name>_<publisher id>`) of an MSIX install,
/// from the folder the exe runs in, which is named
/// `<name>_<version>_<architecture>_<resource id>_<publisher id>`.
fn package_family_name(exe: &Path) -> Option<String> {
    let folder = exe.parent()?.file_name()?.to_str()?;
    let in_windows_apps = exe
        .parent()?
        .parent()?
        .file_name()?
        .to_str()?
        .eq_ignore_ascii_case("WindowsApps");
    let parts: Vec<&str> = folder.split('_').collect();
    match parts.as_slice() {
        [name, _version, _arch, _resource, publisher]
            if in_windows_apps && !name.is_empty() && !publisher.is_empty() =>
        {
            Some(format!("{name}_{publisher}"))
        }
        _ => None,
    }
}

fn webview_data_dir_for(exe: &Path, local_app_data: &Path) -> Option<PathBuf> {
    let family = package_family_name(exe)?;
    Some(
        local_app_data
            .join("Packages")
            .join(family)
            .join("LocalCache")
            .join("WebView2"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_channel() {
        assert_eq!(Channel::detect(true, None), Channel::MacAppStore);
        assert_eq!(
            Channel::detect(
                false,
                Some(Path::new("/Applications/Velvet.app/Contents/MacOS/velvet"))
            ),
            Channel::Direct
        );
        assert_eq!(
            Channel::detect(
                false,
                Some(Path::new(
                    "C:/Program Files/WindowsApps/Velvet_1.0.0.0_x64__abc/velvet.exe"
                ))
            ),
            Channel::MicrosoftStore
        );
        assert_eq!(
            Channel::detect(false, Some(Path::new("C:/Program Files/Velvet/velvet.exe"))),
            Channel::Direct
        );
        assert!(!Channel::Direct.store_managed());
        assert!(Channel::MacAppStore.store_managed());
    }

    #[test]
    fn store_webview_folder_is_in_the_package_folder() {
        let exe = Path::new(
            "C:/Program Files/WindowsApps/SerbanBajdechi.VelvetAPIClient_0.12.1.0_x64__hnfv0aytd5x9p/velvet.exe",
        );
        assert_eq!(
            package_family_name(exe).as_deref(),
            Some("SerbanBajdechi.VelvetAPIClient_hnfv0aytd5x9p")
        );
        assert_eq!(
            webview_data_dir_for(exe, Path::new("C:/Users/me/AppData/Local")),
            Some(PathBuf::from(
                "C:/Users/me/AppData/Local/Packages/SerbanBajdechi.VelvetAPIClient_hnfv0aytd5x9p/LocalCache/WebView2"
            ))
        );
        // Not a Store install.
        assert_eq!(
            package_family_name(Path::new("C:/Program Files/Velvet/velvet.exe")),
            None
        );
        assert_eq!(
            package_family_name(Path::new("C:/Apps/A_1_x64__b/velvet.exe")),
            None
        );
        assert!(Channel::MacAppStore.store_managed());
    }
}
