use crate::engine::models::AppData;
use crate::engine::network::{ClientCertificate, NetworkSettings, DEFAULT_TIMEOUT_SECS};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// Why the network settings could not be applied, when they could not. The
/// app keeps sending with the last settings that worked, or sends nothing
/// when they were already wrong when loaded (`Clients::refusal`).
#[derive(Clone, Copy)]
pub struct NetworkError(pub Signal<Option<String>>);

/// Whether the Network settings dialog is open. Shared so the banner shown
/// while requests are refused can open it.
#[derive(Clone, Copy)]
pub struct NetworkSettingsOpen(pub Signal<bool>);

/// A newer Velvet, once the launch check finds one (see
/// `engine::updates`).
#[derive(Clone, Copy)]
pub struct UpdateAvailable(pub Signal<Option<crate::engine::updates::Update>>);

/// Timeout, proxy, trusted certificate authorities and client certificates for
/// every request. A field is applied when it loses focus, so a path is not
/// read while it is half typed.
#[component]
pub fn NetworkSettingsModal(on_close: EventHandler<()>) -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let error = use_context::<NetworkError>().0;
    let clients = use_context::<Signal<crate::engine::network::Clients>>();
    // Wrong since they were loaded, so there are no earlier settings to send with.
    let blocked = clients.read().refusal().is_some();
    let settings = app_data.read().network.clone();
    let mut edit = move |change: Box<dyn FnOnce(&mut NetworkSettings)>| {
        change(&mut app_data.write().network);
    };

    rsx! {
        div {
            class: theme::MODAL_BACKDROP,
            onclick: move |_| on_close.call(()),
            div {
                class: "{theme::MODAL_PANEL} max-w-2xl max-h-[85vh]",
                onclick: move |e| e.stop_propagation(),

                div { class: "px-6 py-4 border-b border-edge flex items-center justify-between",
                    div { class: "flex items-center gap-3",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center", Globe { size: 18 } }
                        div { class: "flex flex-col",
                            h3 { class: "font-semibold text-base text-slate-100", "Network" }
                            span { class: "text-xs text-slate-500", "Timeout, proxy and certificates for every workspace and the CLI" }
                        }
                    }
                    button {
                        class: theme::ICON_BUTTON,
                        title: "Close",
                        onclick: move |_| on_close.call(()),
                        X { size: 18 }
                    }
                }

                div { class: "flex-1 min-h-0 overflow-auto px-6 py-5 flex flex-col gap-6",
                    if let Some(message) = error.read().clone() {
                        div { class: "flex items-start gap-2 rounded-md border border-red-500/30 bg-red-500/10 px-3 py-2 text-sm text-red-300",
                            AlertCircle { size: 16, class: "mt-0.5 shrink-0" }
                            if blocked {
                                span { "{message}. Requests are not sent until this is fixed." }
                            } else {
                                span { "{message}. Requests use the settings from before this change." }
                            }
                        }
                    }

                    section { class: "flex flex-col gap-2",
                        div { class: theme::SECTION_LABEL, "Timeout" }
                        div { class: "flex items-center gap-2",
                            input {
                                class: "{theme::INPUT_MONO} w-24",
                                r#type: "number",
                                min: "0",
                                value: "{settings.timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS)}",
                                onchange: move |e| {
                                    // Anything that isn't a whole number goes back to the default.
                                    let secs = e.value().trim().parse::<u64>().ok();
                                    edit(Box::new(move |n| {
                                        n.timeout_secs = secs.filter(|s| *s != DEFAULT_TIMEOUT_SECS);
                                    }));
                                },
                            }
                            span { class: "text-sm text-slate-400", "seconds" }
                        }
                        p { class: "text-xs text-slate-500",
                            "How long to wait for a connection, or for more data from the server, before giving up. A download that keeps arriving is never cut off. 0 waits forever."
                        }
                    }

                    section { class: "flex flex-col gap-2",
                        div { class: theme::SECTION_LABEL, "Proxy" }
                        input {
                            class: "{theme::INPUT_MONO} w-full",
                            placeholder: "http://proxy.example.com:8080",
                            value: "{settings.proxy}",
                            onchange: move |e| edit(Box::new(move |n| n.proxy = e.value().trim().to_string())),
                        }
                        input {
                            class: "{theme::INPUT_MONO} w-full",
                            placeholder: "Skip the proxy for: localhost, .internal.example.com",
                            value: "{settings.no_proxy}",
                            disabled: settings.proxy.is_empty(),
                            onchange: move |e| edit(Box::new(move |n| n.no_proxy = e.value())),
                        }
                        p { class: "text-xs text-slate-500",
                            "Put a user name and password in the URL if the proxy needs them. Left empty, Velvet uses the HTTPS_PROXY, HTTP_PROXY and NO_PROXY environment variables."
                        }
                    }

                    section { class: "flex flex-col gap-2",
                        div { class: theme::SECTION_LABEL, "Certificate authorities" }
                        p { class: "text-xs text-slate-500", "PEM files with extra authorities to trust, such as your company's. The built-in ones stay trusted." }
                        for (i, path) in settings.ca_certificates.iter().cloned().enumerate() {
                            div { key: "{i}", class: "flex items-center gap-2",
                                PathInput {
                                    value: path,
                                    placeholder: "/path/to/ca.pem",
                                    on_change: move |v: String| edit(Box::new(move |n| n.ca_certificates[i] = v)),
                                }
                                button {
                                    class: theme::ICON_BUTTON,
                                    title: "Remove",
                                    onclick: move |_| edit(Box::new(move |n| { n.ca_certificates.remove(i); })),
                                    Trash2 { size: 16 }
                                }
                            }
                        }
                        div {
                            button {
                                class: theme::BUTTON_GHOST,
                                onclick: move |_| {
                                    spawn(async move {
                                        if let Some(path) = pick_file().await {
                                            edit(Box::new(move |n| n.ca_certificates.push(path)));
                                        }
                                    });
                                },
                                Plus { size: 16 }
                                "Add certificate authority"
                            }
                        }
                    }

                    section { class: "flex flex-col gap-2",
                        div { class: theme::SECTION_LABEL, "Client certificates" }
                        p { class: "text-xs text-slate-500",
                            "Sent to the hosts that ask for one (mutual TLS). Use a host like api.example.com, *.example.com, or add a port. The key can be in the certificate's PEM file."
                        }
                        for (i, cert) in settings.client_certificates.iter().cloned().enumerate() {
                            ClientCertificateRow {
                                key: "{i}",
                                cert,
                                on_change: move |c: ClientCertificate| edit(Box::new(move |n| n.client_certificates[i] = c)),
                                on_remove: move |_| edit(Box::new(move |n| { n.client_certificates.remove(i); })),
                            }
                        }
                        div {
                            button {
                                class: theme::BUTTON_GHOST,
                                onclick: move |_| edit(Box::new(|n| n.client_certificates.push(ClientCertificate::default()))),
                                Plus { size: 16 }
                                "Add client certificate"
                            }
                        }
                    }
                }

                div { class: "px-6 py-3 border-t border-edge flex justify-end",
                    button { class: theme::BUTTON_PRIMARY, onclick: move |_| on_close.call(()), "Done" }
                }
            }
        }
    }
}

#[component]
fn ClientCertificateRow(
    cert: ClientCertificate,
    on_change: EventHandler<ClientCertificate>,
    on_remove: EventHandler<()>,
) -> Element {
    let base = cert.clone();
    let with = move |change: fn(&mut ClientCertificate, String)| {
        let cert = base.clone();
        move |value: String| {
            let mut cert = cert.clone();
            change(&mut cert, value);
            on_change.call(cert);
        }
    };
    let set_host = with(|c, v| c.host = v.trim().to_string());
    let set_certificate = with(|c, v| c.certificate = v);
    let set_key = with(|c, v| c.key = v);
    rsx! {
        div { class: "rounded-lg border border-edge p-3 flex flex-col gap-2",
            div { class: "flex items-center gap-2",
                input {
                    class: "{theme::INPUT_MONO} flex-1",
                    placeholder: "api.example.com",
                    value: "{cert.host}",
                    onchange: move |e| set_host(e.value()),
                }
                button {
                    class: theme::ICON_BUTTON,
                    title: "Remove",
                    onclick: move |_| on_remove.call(()),
                    Trash2 { size: 16 }
                }
            }
            PathInput { value: cert.certificate.clone(), placeholder: "Certificate (PEM)", on_change: set_certificate }
            PathInput { value: cert.key.clone(), placeholder: "Private key (PEM), if not in the certificate file", on_change: set_key }
        }
    }
}

/// A file path with a button to pick the file.
#[component]
fn PathInput(value: String, placeholder: &'static str, on_change: EventHandler<String>) -> Element {
    rsx! {
        div { class: "flex flex-1 items-center gap-2",
            input {
                class: "{theme::INPUT_MONO} flex-1 min-w-0",
                placeholder,
                value: "{value}",
                onchange: move |e| on_change.call(e.value().trim().to_string()),
            }
            button {
                class: theme::ICON_BUTTON,
                title: "Choose a file",
                onclick: move |_| {
                    spawn(async move {
                        if let Some(path) = pick_file().await {
                            on_change.call(path);
                        }
                    });
                },
                FolderOpen { size: 16 }
            }
        }
    }
}

async fn pick_file() -> Option<String> {
    let handle = rfd::AsyncFileDialog::new()
        .add_filter("PEM", &["pem", "crt", "cer", "key"])
        .add_filter("All files", &["*"])
        .pick_file()
        .await?;
    Some(handle.path().display().to_string())
}
