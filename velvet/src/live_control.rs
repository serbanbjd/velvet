//! Lets `velvet-cli` change the open app's data (see `engine::control`).
//!
//! The socket thread answers requests from a mirror of the app's data and
//! saves accepted changes itself, so the CLI never waits on this window
//! (macOS pauses a background window's web view, and with it the app's
//! tasks). The window keeps the mirror in step with its own state and picks
//! up the CLI's changes whenever it next runs.

use crate::engine::control;
use crate::engine::models::AppData;
use crate::engine::persistence::get_app_data_file_path;
use dioxus::prelude::*;

/// Tells the window's own save whether it may write. While a CLI change the
/// window hasn't applied yet is pending, the socket thread has already saved
/// newer data than the window holds, and a save from the window would undo it.
#[derive(Clone, Default)]
pub struct LiveControl {
    #[cfg(any(unix, windows))]
    mirror: Option<std::sync::Arc<std::sync::Mutex<control::Mirror>>>,
}

impl LiveControl {
    pub fn window_may_save(&self) -> bool {
        #[cfg(any(unix, windows))]
        if let Some(mirror) = &self.mirror {
            let mirror = lock(mirror);
            return mirror.puts == mirror.applied_puts;
        }
        true
    }
}

pub fn use_live_control(mut app_data: Signal<AppData>) -> LiveControl {
    #[cfg(any(unix, windows))]
    {
        let mirror = use_hook(|| {
            std::sync::Arc::new(std::sync::Mutex::new(control::Mirror {
                data: app_data.peek().clone(),
                data_file: get_app_data_file_path(),
                ..control::Mirror::default()
            }))
        });

        use_hook({
            let mirror = mirror.clone();
            move || {
                let (sender, mut receiver) =
                    tokio::sync::mpsc::unbounded_channel::<control::WindowEvent>();
                if let Err(err) = control::listen(mirror.clone(), move |event| {
                    let _ = sender.send(event);
                }) {
                    eprintln!("velvet: live control is off: {}", err);
                    crate::engine::diagnostics::record(
                        "velvet-cli live control is off",
                        &err.to_string(),
                    );
                    return;
                }
                spawn(async move {
                    while let Some(event) = receiver.recv().await {
                        match event {
                            control::WindowEvent::Apply { library, put } => {
                                library.apply_to(&mut app_data.write());
                                lock(&mirror).applied_puts = put;
                            }
                            control::WindowEvent::Focus => {
                                let window = dioxus::desktop::window();
                                window.set_minimized(false);
                                window.set_visible(true);
                                window.set_focus();
                            }
                        }
                    }
                });
            }
        });

        // Keep the mirror in step with edits made in the window.
        let handle = LiveControl {
            mirror: Some(mirror.clone()),
        };
        use_effect(move || {
            let data = app_data.read();
            lock(&mirror).sync_from_window(&data, get_app_data_file_path());
        });
        handle
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = app_data;
        LiveControl::default()
    }
}

#[cfg(any(unix, windows))]
fn lock(mirror: &std::sync::Mutex<control::Mirror>) -> std::sync::MutexGuard<'_, control::Mirror> {
    mirror
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
