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
use domain::events::{ActionOutcome, DomainEvent, QueueEntrySnapshot, QueueEvent};
use model::event::PlatformEventPayload;
use model::queue::entry::QueueStatus;

use crate::widget_api::protocol::{
    PublicWsServerMessage, WsActionOutcome, WsAuthRole, WsClientMessage, WsPlatformEvent,
    WsServerMessage, WsSpinInfo,
};
use crate::widget_api::queue::QueueEntryResponse;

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

fn event_user_name(payload: &PlatformEventPayload) -> Option<&str> {
    match payload {
        PlatformEventPayload::ChatMessage(msg) => Some(msg.user_name.as_str()),
        PlatformEventPayload::RewardRedemption(red) => Some(red.user_name.as_str()),
        _ => None,
    }
}

fn public_event(event: &DomainEvent) -> Option<PublicWsServerMessage> {
    match event {
        DomainEvent::Queue(QueueEvent::Started {
            entry,
            slot_id,
            slot_name,
            slot_rarity,
            ..
        }) => Some(PublicWsServerMessage::SpinStarted {
            entry_id: entry.id,
            slot_id: *slot_id,
            slot_name: slot_name.clone(),
            slot_rarity: slot_rarity.clone(),
            user_name: entry.user_name.clone(),
        }),
        DomainEvent::Queue(QueueEvent::Completed { entry, .. }) => {
            Some(PublicWsServerMessage::SpinCompleted { entry_id: entry.id })
        }
        DomainEvent::Queue(QueueEvent::TimedOut { entry, .. }) => {
            Some(PublicWsServerMessage::SpinError { entry_id: entry.id })
        }
        DomainEvent::Queue(_)
        | DomainEvent::Platform { .. }
        | DomainEvent::RuleTriggered { .. }
        | DomainEvent::ActionFinished { .. } => None,
    }
}

fn queue_entry_message(
    state: &AppState,
    entry: &QueueEntrySnapshot,
    status: QueueStatus,
    spin: Option<WsSpinInfo>,
    revision: u64,
) -> WsServerMessage {
    let slot_name = spin
        .as_ref()
        .map(|spin| spin.slot_name.clone())
        .or_else(|| {
            entry
                .result_slot_id
                .and_then(|id| state.slot_service.get_name(id))
        });
    WsServerMessage::QueueEntry {
        entry: QueueEntryResponse::from_snapshot(entry, status, slot_name),
        spin,
        revision,
    }
}

fn private_event(state: &AppState, event: &DomainEvent) -> Option<WsServerMessage> {
    match event {
        DomainEvent::Platform { event } => {
            let projected = match &event.payload {
                PlatformEventPayload::ChatMessage(msg) => WsPlatformEvent::ChatMessage {
                    user_name: msg.user_name.clone(),
                    text: msg.text.clone(),
                },
                PlatformEventPayload::RewardRedemption(red) => WsPlatformEvent::RewardRedemption {
                    user_name: red.user_name.clone(),
                    reward_title: red.reward_title.clone(),
                    reward_cost: red.reward_cost,
                },
                _ => return None,
            };
            Some(WsServerMessage::PlatformEvent {
                platform: event.platform,
                event_id: event.event_id.clone(),
                event: projected,
            })
        }
        DomainEvent::RuleTriggered {
            rule_id,
            rule_name,
            action_id,
            source,
        } => Some(WsServerMessage::RuleTriggered {
            rule_id: *rule_id,
            rule_name: rule_name.clone(),
            action_id: *action_id,
            platform: source.platform,
            user_name: event_user_name(&source.payload)?.to_string(),
        }),
        DomainEvent::ActionFinished {
            action_id,
            source,
            outcome,
        } => Some(WsServerMessage::ActionFinished {
            action_id: *action_id,
            platform: source.platform,
            event_id: source.event_id.clone(),
            outcome: match outcome {
                ActionOutcome::Succeeded => WsActionOutcome::Succeeded,
                ActionOutcome::Failed { message } => WsActionOutcome::Failed {
                    error: message.clone(),
                },
            },
        }),
        DomainEvent::Queue(queue_event) => {
            let revision = queue_event.revision().get();
            Some(match queue_event {
                QueueEvent::Enqueued { entry, .. } => {
                    queue_entry_message(state, entry, QueueStatus::Pending, None, revision)
                }
                QueueEvent::Started {
                    entry,
                    slot_id,
                    slot_name,
                    slot_rarity,
                    ..
                } => queue_entry_message(
                    state,
                    entry,
                    QueueStatus::Spinning,
                    Some(WsSpinInfo {
                        slot_id: *slot_id,
                        slot_name: slot_name.clone(),
                        slot_rarity: slot_rarity.clone(),
                    }),
                    revision,
                ),
                QueueEvent::Completed { entry, .. } => {
                    queue_entry_message(state, entry, QueueStatus::Completed, None, revision)
                }
                QueueEvent::Cancelled { entry, .. } => {
                    queue_entry_message(state, entry, QueueStatus::Cancelled, None, revision)
                }
                QueueEvent::TimedOut { entry, .. } => {
                    queue_entry_message(state, entry, QueueStatus::Error, None, revision)
                }
                QueueEvent::Purged { entry_ids, .. } => WsServerMessage::QueuePurged {
                    entry_ids: entry_ids.clone(),
                    revision,
                },
            })
        }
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

    let mut rx = state.events.subscribe();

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
                    let Some(message) = private_event(&state, &event) else {
                        continue;
                    };
                    if !send_json(&mut socket, &message).await {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!("ws client lagged, closing for resync, skipped {n} events");
                    break;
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
    let mut rx = state.events.subscribe();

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
                    tracing::warn!(
                        "public ws client lagged, closing for resync, skipped {n} events"
                    );
                    break;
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
