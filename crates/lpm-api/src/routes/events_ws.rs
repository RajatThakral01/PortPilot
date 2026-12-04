//! WebSocket event stream at `/api/v1/events`.
//!
//! The first client message must be `{"type":"auth","token":"…"}` within
//! 5 s (close code 4401 otherwise). Logs are only pushed for subscribed
//! services and batched every 100 ms; lagging clients get `resync`.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::Response;
use lpm_domain::event::{DomainEvent, LogLine};
use lpm_domain::ids::ServiceId;
use serde::Deserialize;
use serde_json::{json, Value};
use time::format_description::well_known::Rfc3339;
use tokio::sync::broadcast::error::RecvError;

use crate::security::token_matches;
use crate::state::AppState;

/// Close code for failed authentication.
pub const CLOSE_UNAUTHORIZED: u16 = 4401;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ClientMsg {
    Auth { token: String },
    SubscribeLogs { service_ids: Vec<ServiceId> },
    UnsubscribeLogs { service_ids: Vec<ServiceId> },
}

/// `GET /api/v1/events` (WebSocket upgrade).
pub async fn upgrade(State(st): State<AppState>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(64 * 1024)
        .on_upgrade(move |socket| session(st, socket))
}

fn now() -> String {
    lpm_domain::now().format(&Rfc3339).unwrap_or_default()
}

fn envelope(ty: &str, data: Value) -> Message {
    Message::Text(
        json!({ "type": ty, "ts": now(), "data": data })
            .to_string()
            .into(),
    )
}

fn event_message(e: &DomainEvent) -> Option<Message> {
    let mut v = serde_json::to_value(e).ok()?;
    let obj = v.as_object_mut()?;
    obj.insert("ts".into(), Value::String(now()));
    Some(Message::Text(v.to_string().into()))
}

async fn close(mut socket: WebSocket, code: u16, reason: &str) {
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code,
            reason: reason.to_string().into(),
        })))
        .await;
}

async fn session(st: AppState, mut socket: WebSocket) {
    // --- authentication handshake
    let authed = match tokio::time::timeout(Duration::from_secs(5), socket.recv()).await {
        Ok(Some(Ok(Message::Text(t)))) => {
            matches!(serde_json::from_str::<ClientMsg>(&t), Ok(ClientMsg::Auth { token }) if token_matches(&st.token, &token))
        }
        _ => false,
    };
    if !authed {
        close(socket, CLOSE_UNAUTHORIZED, "unauthorized").await;
        return;
    }
    if socket
        .send(envelope("hello", json!({ "version": st.version })))
        .await
        .is_err()
    {
        return;
    }

    let mut events = st.core.subscribe();
    let mut shutdown = st.shutdown.clone();
    let mut subscribed: HashSet<ServiceId> = HashSet::new();
    let mut pending: HashMap<ServiceId, Vec<LogLine>> = HashMap::new();
    let mut flush = tokio::time::interval(Duration::from_millis(100));
    flush.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            ev = events.recv() => match ev {
                Ok(DomainEvent::Log { service_id, line }) => {
                    if subscribed.contains(&service_id) {
                        pending.entry(service_id).or_default().push(line);
                    }
                }
                Ok(e) => {
                    if let Some(m) = event_message(&e) {
                        if socket.send(m).await.is_err() { break; }
                    }
                }
                Err(RecvError::Lagged(_)) => {
                    pending.clear();
                    if socket.send(envelope("resync", json!({}))).await.is_err() { break; }
                }
                Err(RecvError::Closed) => break,
            },
            _ = flush.tick() => {
                for (service_id, lines) in pending.drain() {
                    let m = envelope("service.log", json!({ "service_id": service_id, "lines": lines }));
                    if socket.send(m).await.is_err() { return; }
                }
            }
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(t))) => match serde_json::from_str::<ClientMsg>(&t) {
                    Ok(ClientMsg::SubscribeLogs { service_ids }) => subscribed.extend(service_ids.into_iter().take(200)),
                    Ok(ClientMsg::UnsubscribeLogs { service_ids }) => {
                        for s in service_ids { subscribed.remove(&s); pending.remove(&s); }
                    }
                    _ => {}
                },
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {}
            },
            _ = shutdown.changed() => {
                close(socket, 1001, "server shutting down").await;
                return;
            }
        }
    }
}
