//! Lets `velvet-cli` change the open app's data (see `engine::control`).
//! Requests arrive on a socket thread and are applied here, on the UI side,
//! so the sidebar updates right away and the usual save picks them up.

use crate::engine::control;
use crate::engine::models::AppData;
use crate::engine::persistence::get_app_data_file_path;
use dioxus::prelude::*;

pub fn use_live_control(mut app_data: Signal<AppData>) {
    use_hook(move || {
        #[cfg(unix)]
        {
            let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel::<control::Incoming>();
            match control::listen(move |incoming| sender.send(incoming).is_ok()) {
                Ok(()) => {
                    spawn(async move {
                        while let Some(incoming) = receiver.recv().await {
                            let mut data = app_data.read().clone();
                            let (response, changed) = control::handle(&mut data, get_app_data_file_path(), incoming.request);
                            if changed {
                                app_data.set(data);
                            }
                            let _ = incoming.reply.send(response);
                        }
                    });
                }
                Err(err) => eprintln!("velvet: live control is off: {}", err),
            }
        }
    });
}
