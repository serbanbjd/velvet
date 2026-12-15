//! How this copy of Velvet was installed: downloaded from the website or
//! GitHub, or from an app store. Store builds are updated by the store and
//! run sandboxed (macOS) or packaged (Windows), so the app hides the things
//! that only make sense for a direct download: its own update check and
//! "Install Command Line Tool".

use std::path::Path;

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

    /// The store installs updates, so the app shouldn't look for them.
    pub fn store_managed(self) -> bool {
        self != Channel::Direct
    }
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
}
