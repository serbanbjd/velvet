//! The app's open WebSocket connections, one per tab at most.
//!
//! A connection runs in a task of its own ([`spawn_forever`], so opening
//! another page doesn't end it) and reports into its tab's
//! [`RequestState::ws_log`]. The app talks to it through the sender kept
//! here; dropping that sender closes the connection, which is how closing
//! a tab or switching workspace ends it (see [`close_orphans`]).

use crate::components::workbench::{AppDataSignal, RunningSends};
use crate::engine::models::{AppData, RequestState, Workspace};
use crate::engine::network::Clients;
use crate::engine::variables::{folder_path_for, request_scope};
use crate::engine::websocket::{
    connect_request, now_ms, resolve_message, run_session, WsCommand, WsDirection, WsState,
};
use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use std::collections::HashMap;
use tokio::sync::mpsc::UnboundedSender;

/// The open connections, by tab id. Provided by the app root.
#[derive(Clone, Copy)]
pub struct LiveSockets(pub Signal<HashMap<usize, LiveSocket>>);

/// An open connection: the workspace it was opened in, an id of its own,
/// and its sender.
pub type LiveSocket = (String, u64, UnboundedSender<WsCommand>);

/// Applies `f` to the request of tab `tab_id`, if that tab is still open.
fn with_request(
    mut workspace: Signal<Workspace>,
    tab_id: usize,
    f: impl FnOnce(&mut RequestState),
) {
    let mut ws = workspace.write();
    if let Some(tab) = ws.tabs.iter_mut().find(|t| t.id == tab_id) {
        f(&mut tab.request);
    }
}

/// Opens the connection of the WebSocket request in tab `tab_id`.
pub fn connect(
    mut workspace: Signal<Workspace>,
    app_data: Signal<AppData>,
    clients: Signal<Clients>,
    sockets: LiveSockets,
    running: RunningSends,
    tab_id: usize,
) {
    let started = {
        let mut ws = workspace.write();
        ws.tabs
            .iter_mut()
            .find(|t| t.id == tab_id)
            .filter(|t| !t.request.ws_log.is_active())
            .map(|t| {
                let log = &mut t.request.ws_log;
                log.state = WsState::Connecting;
                log.handshake = None;
                log.push(
                    WsDirection::Info,
                    format!("Connecting to {}", t.request.url),
                    false,
                    0,
                );
                (t.request.clone(), t.saved_id.clone())
            })
    };
    let Some((request, saved_id)) = started else {
        return;
    };
    let workspace_id = app_data.peek().active_workspace_id.clone();
    let LiveSockets(mut live) = sockets;
    let RunningSends(mut tasks) = running;
    // A connection reports only while its workspace is open: tab ids of
    // another workspace may be the same.
    let here = {
        let workspace_id = workspace_id.clone();
        move || app_data.peek().active_workspace_id == workspace_id
    };
    let report = move |f: &mut dyn FnMut(&mut RequestState)| {
        if here() {
            with_request(workspace, tab_id, f);
        }
    };
    // This connection's task, set once it is spawned: the task removes its
    // own entries only, since a tab of another workspace may have the same
    // id and its own entries by now.
    let me = std::rc::Rc::new(std::cell::Cell::new(None::<dioxus::core::Task>));
    let me_inside = me.clone();
    let task = spawn_forever(async move {
        let result = connect_request(
            &AppDataSignal(app_data),
            &clients(),
            request,
            saved_id.as_deref(),
            true,
        )
        .await;
        // Its workspace was closed while connecting: dropping the
        // connection closes it, and the open workspace's same-id tab is
        // left alone.
        let moved_on = app_data.peek().active_workspace_id != workspace_id;
        match result {
            Ok(_) if moved_on => {}
            Ok(connection) => {
                let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                // Not the sender: holding one would keep the connection open.
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
                let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                live.write().insert(tab_id, (workspace_id, id, tx));
                let handshake = connection.handshake.clone();
                report(&mut |r| {
                    let log = &mut r.ws_log;
                    log.state = WsState::Connected;
                    log.connected_at = Some(now_ms());
                    log.push(
                        WsDirection::Info,
                        format!(
                            "Connected ({} {} in {})",
                            handshake.status,
                            handshake.status_text,
                            crate::theme::format_duration(handshake.time_ms)
                        ),
                        false,
                        0,
                    );
                    log.handshake = Some(handshake.clone());
                });
                run_session(connection, rx, move |event| {
                    let mut event = Some(event);
                    report(&mut |r| {
                        if let Some(event) = event.take() {
                            r.ws_log.apply(event);
                        }
                    });
                })
                .await;
                let ours = live
                    .peek()
                    .get(&tab_id)
                    .is_some_and(|(_, entry, _)| *entry == id);
                if ours {
                    live.write().remove(&tab_id);
                }
            }
            Err(err) => report(&mut |r| {
                let log = &mut r.ws_log;
                log.state = WsState::Disconnected;
                log.handshake = err.response.as_deref().cloned();
                log.push(WsDirection::Error, err.message.clone(), false, 0);
            }),
        }
        let ours =
            me_inside.get().is_some() && tasks.peek().get(&tab_id).copied() == me_inside.get();
        if ours {
            tasks.write().remove(&tab_id);
        }
    });
    me.set(Some(task));
    tasks.write().insert(tab_id, task);
}

/// Closes the connection of tab `tab_id`, or stops it while connecting.
pub fn disconnect(
    workspace: Signal<Workspace>,
    sockets: LiveSockets,
    running: RunningSends,
    tab_id: usize,
) {
    let LiveSockets(live) = sockets;
    let RunningSends(mut tasks) = running;
    if let Some((_, _, sender)) = live.peek().get(&tab_id) {
        if sender.send(WsCommand::Close).is_ok() {
            with_request(workspace, tab_id, |r| r.ws_log.state = WsState::Closing);
            return;
        }
    }
    // Still connecting: stop trying.
    if let Some(task) = tasks.write().remove(&tab_id) {
        task.cancel();
    }
    with_request(workspace, tab_id, |r| {
        if r.ws_log.is_active() {
            r.ws_log.state = WsState::Disconnected;
            r.ws_log.connected_at = None;
            r.ws_log
                .push(WsDirection::Info, "Cancelled".to_string(), false, 0);
        }
    });
}

/// Sends `text` on tab `tab_id`'s connection, with its `{{variables}}`
/// filled in from the request's scope.
pub fn send_message(
    workspace: Signal<Workspace>,
    app_data: Signal<AppData>,
    sockets: LiveSockets,
    tab_id: usize,
    text: String,
) {
    let saved_id = workspace
        .peek()
        .tabs
        .iter()
        .find(|t| t.id == tab_id)
        .and_then(|t| t.saved_id.clone());
    let scope = {
        let data = app_data.peek();
        let at = folder_path_for(&data, saved_id.as_deref());
        request_scope(&data, at.as_deref())
    };
    let resolved = resolve_message(&text, scope.as_ref());
    let sender = sockets.0.peek().get(&tab_id).map(|(_, _, s)| s.clone());
    match (resolved, sender) {
        (Ok(text), Some(sender)) => {
            if sender.send(WsCommand::Send(text)).is_err() {
                with_request(workspace, tab_id, |r| {
                    r.ws_log.push(
                        WsDirection::Error,
                        "Not sent: the connection is closed.".into(),
                        false,
                        0,
                    )
                });
            }
        }
        (Ok(_), None) => with_request(workspace, tab_id, |r| {
            r.ws_log.push(
                WsDirection::Error,
                "Not sent: connect first.".into(),
                false,
                0,
            )
        }),
        (Err(message), _) => with_request(workspace, tab_id, |r| {
            r.ws_log.push(WsDirection::Error, message, false, 0)
        }),
    }
}

/// Closes the connections whose tab was closed, or that belong to another
/// workspace than the open one. Run whenever the tabs change.
pub fn close_orphans(
    workspace: Signal<Workspace>,
    app_data: Signal<AppData>,
    sockets: LiveSockets,
) {
    let LiveSockets(mut live) = sockets;
    // Read before the early return, so the effect calling this runs again
    // when the tabs, the workspace or the connections change.
    let open: Vec<usize> = workspace.read().tabs.iter().map(|t| t.id).collect();
    let workspace_id = app_data.read().active_workspace_id.clone();
    let orphans: Vec<usize> = live
        .read()
        .iter()
        .filter(|(id, (ws, _, _))| !open.contains(id) || *ws != workspace_id)
        .map(|(id, _)| *id)
        .collect();
    if !orphans.is_empty() {
        let mut live = live.write();
        for id in orphans {
            // Dropping the sender closes the connection normally.
            live.remove(&id);
        }
    }
}
