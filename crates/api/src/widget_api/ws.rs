use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::routing::get;
use better_tokio_select::tokio_select;
use serde::Serialize;
use subtle::ConstantTimeEq;
use tokio::sync::broadcast;

use composition::presence::{PresenceSnapshot, WsClientRole};
use composition::state::AppState;
use domain::queue::events::SpinEvent;

use crate::widget_api::protocol::{
    PublicWsServerMessage, WsAuthRole, WsClientMessage, WsServerMessage,
};

fn validate_token(state: &AppState, token: &str) -> bool {
    token
        .as_bytes()
        .ct_eq(state.config.widget_access_key().as_bytes())
        .into()
}

fn presence_message(snapshot: PresenceSnapshot) -> WsServerMessage {
    WsServerMessage::Presence {
        dock: snapshot.dock > 0,
        widget_count: snapshot.widget,
        overlay_count: snapshot.overlay,
    }
}

fn client_role(role: WsAuthRole) -> WsClientRole {
    match role {
        WsAuthRole::Dock => WsClientRole::Dock,
        WsAuthRole::Widget => WsClientRole::Widget,
    }
}

fn public_event(event: &SpinEvent) -> Option<PublicWsServerMessage> {
    match event {
        SpinEvent::Started {
            entry_id,
            slot_id,
            slot_name,
            slot_rarity,
            user_name,
        } => Some(PublicWsServerMessage::SpinStarted {
            entry_id: *entry_id,
            slot_id: *slot_id,
            slot_name: slot_name.clone(),
            slot_rarity: slot_rarity.clone(),
            user_name: user_name.clone(),
        }),
        SpinEvent::Completed { entry_id } => Some(PublicWsServerMessage::SpinCompleted {
            entry_id: *entry_id,
        }),
        SpinEvent::Error { entry_id } => Some(PublicWsServerMessage::SpinError {
            entry_id: *entry_id,
        }),
    }
}

fn private_event(event: &SpinEvent) -> WsServerMessage {
    match event {
        SpinEvent::Started {
            entry_id,
            slot_id,
            slot_name,
            slot_rarity,
            user_name,
        } => WsServerMessage::SpinStarted {
            entry_id: *entry_id,
            slot_id: *slot_id,
            slot_name: slot_name.clone(),
            slot_rarity: slot_rarity.clone(),
            user_name: user_name.clone(),
        },
        SpinEvent::Completed { entry_id } => WsServerMessage::SpinCompleted {
            entry_id: *entry_id,
        },
        SpinEvent::Error { entry_id } => WsServerMessage::SpinError {
            entry_id: *entry_id,
        },
    }
}

async fn handle_message(state: &AppState, msg: WsClientMessage) -> WsServerMessage {
    match msg {
        WsClientMessage::Auth { token, .. } => {
            if validate_token(state, &token) {
                WsServerMessage::AuthOk
            } else {
                WsServerMessage::AuthErr
            }
        }
        WsClientMessage::Complete { entry_id } => {
            match state.queue_service.complete(entry_id).await {
                Ok(()) => WsServerMessage::CompleteOk { entry_id },
                Err(e) => WsServerMessage::CompleteErr {
                    entry_id,
                    error: e.to_string(),
                },
            }
        }
    }
}

pub async fn private_ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_private_socket(socket, state))
}

pub async fn public_ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_public_socket(socket, state))
}

async fn handle_private_socket(mut socket: WebSocket, state: AppState) {
    let Some(Ok(Message::Text(text))) = socket.recv().await else {
        return;
    };
    let Ok(msg) = serde_json::from_str::<WsClientMessage>(&text) else {
        return;
    };
    let WsClientMessage::Auth { role, .. } = &msg else {
        return;
    };
    let role = client_role(*role);
    let reply = handle_message(&state, msg).await;
    let Ok(json) = serde_json::to_string(&reply) else {
        return;
    };
    if socket.send(Message::Text(json.into())).await.is_err() {
        return;
    }
    if !matches!(reply, WsServerMessage::AuthOk) {
        return;
    }

    let _presence_guard = state.presence.add(role);
    let mut presence_rx = state.presence.subscribe();
    let initial = presence_message(state.presence.snapshot());
    if !send_json(&mut socket, &initial).await {
        return;
    }

    let mut rx = state.event_publisher.subscribe();

    tracing::info!(role = role.as_ref(), "private ws client connected");

    loop {
        tokio_select!(match .. {
            .. if let changed = presence_rx.changed() => match changed {
                Ok(()) => {
                    let snapshot = *presence_rx.borrow_and_update();
                    if !send_json(&mut socket, &presence_message(snapshot)).await {
                        break;
                    }
                }
                Err(_) => break,
            },
            .. if let result = rx.recv() => match result {
                Ok(event) => {
                    if !send_json(&mut socket, &private_event(&event)).await {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!("ws client lagged, skipped {n} events");
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },
            .. if let msg = socket.recv() => match msg {
                Some(Ok(Message::Text(text))) => {
                    let Ok(msg) = serde_json::from_str::<WsClientMessage>(&text) else {
                        continue;
                    };
                    let reply = handle_message(&state, msg).await;
                    if !send_json(&mut socket, &reply).await {
                        break;
                    }
                }
                Some(Ok(Message::Close(_))) | None => break,
                Some(Err(_)) => break,
                _ => {}
            },
        })
    }

    tracing::debug!(role = role.as_ref(), "private ws client disconnected");
}

async fn handle_public_socket(mut socket: WebSocket, state: AppState) {
    let _presence_guard = state.presence.add(WsClientRole::Overlay);
    let mut rx = state.event_publisher.subscribe();

    tracing::info!("public ws client connected");

    loop {
        tokio_select!(match .. {
            .. if let result = rx.recv() => match result {
                Ok(event) => {
                    let Some(message) = public_event(&event) else {
                        continue;
                    };
                    if !send_json(&mut socket, &message).await {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!("public ws client lagged, skipped {n} events");
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },
            .. if let msg = socket.recv() => match msg {
                Some(Ok(Message::Text(_))) => continue,
                Some(Ok(Message::Close(_))) | None => break,
                Some(Err(_)) => break,
                _ => {}
            },
        })
    }

    tracing::debug!("public ws client disconnected");
}

async fn send_json<T: Serialize>(socket: &mut WebSocket, message: &T) -> bool {
    match serde_json::to_string(message) {
        Ok(json) => socket.send(Message::Text(json.into())).await.is_ok(),
        Err(_) => false,
    }
}

pub fn private_router() -> axum::Router<AppState> {
    axum::Router::new().route("/ws", get(private_ws_handler))
}

pub fn public_router() -> axum::Router<AppState> {
    axum::Router::new().route("/public/ws", get(public_ws_handler))
}

#[cfg(test)]
#[path = "ws.test.rs"]
mod tests;
