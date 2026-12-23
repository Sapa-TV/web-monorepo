use std::sync::Arc;

use chrono::Utc;
use serde_json::Value;

use crate::test_fixtures::test_state;
use crate::widget_api::protocol::{
    PublicWsServerMessage, WsActionOutcome, WsAuthRole, WsClientMessage, WsPlatformEvent,
    WsServerMessage, WsSpinInfo,
};
use crate::widget_api::queue::QueueEntryResponse;
use crate::widget_api::ws::{handle_message, presence_message, private_event, public_event};
use composition::presence::PresenceSnapshot;
use composition::state::AppState;
use domain::events::{ActionOutcome, DomainEvent, QueueEntrySnapshot, QueueEvent, QueueRevision};
use domain::roulette::slot_service::{RouletteSlot, RouletteSlotId};
use model::actions::ActionId;
use model::event::PlatformEvent;
use model::platform::PlatformId;
use model::queue::entry::{QueueEntry, QueueEntryId, QueueStatus};
use model::roulette::rarity::{Rarity, RarityId};
use model::rules::rule::RuleId;
use model::user::UserId;

async fn setup_spinning(state: &AppState) -> QueueEntryId {
    state
        .rarity_service
        .save(Rarity::new(
            RarityId::new(1),
            "common",
            "Common",
            "c.png",
            "#fff",
        ))
        .await
        .unwrap();
    state
        .slot_service
        .add_slot(RouletteSlot::new(
            RouletteSlotId::new(0),
            "test_slot",
            RarityId::new(1),
            100,
            "test",
        ))
        .await
        .unwrap();
    let user_id = state.user_service.create("user1").await.unwrap().id;
    state.queue_service.enqueue(user_id, "user1").await.unwrap();
    let (entry, _slot) = state.queue_service.dequeue_next().await.unwrap();
    entry.id
}

fn snapshot(id: u32, user_name: &str) -> QueueEntrySnapshot {
    let now = Utc::now();
    let entry = QueueEntry::new(
        QueueEntryId::new(id),
        UserId::new(1),
        user_name,
        QueueStatus::Pending,
        None,
        now,
        now,
    )
    .with_platform(Some(PlatformId::TWITCH));
    QueueEntrySnapshot::from(&entry)
}

fn started_event(entry: QueueEntrySnapshot) -> DomainEvent {
    DomainEvent::Queue(QueueEvent::Started {
        entry,
        slot_id: RouletteSlotId::new(2),
        slot_name: "jackpot".to_string(),
        slot_rarity: "legendary".to_string(),
        revision: QueueRevision::new(5),
    })
}

fn completed_event(entry: QueueEntrySnapshot) -> DomainEvent {
    DomainEvent::Queue(QueueEvent::Completed {
        entry,
        revision: QueueRevision::new(6),
    })
}

fn timed_out_event(entry: QueueEntrySnapshot) -> DomainEvent {
    DomainEvent::Queue(QueueEvent::TimedOut {
        entry,
        revision: QueueRevision::new(7),
    })
}

fn chat_event() -> Arc<PlatformEvent> {
    Arc::new(PlatformEvent::chat_message(
        PlatformId::TWITCH,
        "msg-1",
        "1".to_string(),
        "viewer".to_string(),
        "hello".to_string(),
    ))
}

fn reward_event() -> Arc<PlatformEvent> {
    Arc::new(PlatformEvent::reward_redemption(
        PlatformId::TWITCH,
        "red-1",
        "1".to_string(),
        "viewer".to_string(),
        "reward-9".to_string(),
        "Spin".to_string(),
        500,
        "please".to_string(),
        "unfulfilled".to_string(),
    ))
}

#[tokio::test]
async fn auth_handshake_validates_token() {
    let state = test_state().await;

    let ok = handle_message(
        &state,
        WsClientMessage::Auth {
            token: "test-key".to_string(),
            role: WsAuthRole::Dock,
        },
    )
    .await;
    assert!(matches!(ok, WsServerMessage::AuthOk));

    let bad = handle_message(
        &state,
        WsClientMessage::Auth {
            token: "wrong-key".to_string(),
            role: WsAuthRole::Widget,
        },
    )
    .await;
    assert!(matches!(bad, WsServerMessage::AuthErr));
}

#[test]
fn auth_without_role_or_with_overlay_role_is_rejected_by_deserialization() {
    let parsed = serde_json::from_str::<WsClientMessage>(r#"{"type":"auth","token":"k"}"#);
    assert!(parsed.is_err(), "auth requires a role field");

    let parsed =
        serde_json::from_str::<WsClientMessage>(r#"{"type":"auth","token":"k","role":"overlay"}"#);
    assert!(
        parsed.is_err(),
        "overlay cannot authenticate as a private role"
    );

    let parsed =
        serde_json::from_str::<WsClientMessage>(r#"{"type":"auth","token":"k","role":"widget"}"#);
    assert!(parsed.is_ok());
}

#[tokio::test]
async fn presence_snapshot_serializes_with_type_tag() {
    let msg = presence_message(PresenceSnapshot::new(2, 3, 4));
    let json: Value = serde_json::to_value(&msg).unwrap();
    assert_eq!(json["type"], "presence");
    assert_eq!(json["dock"], true);
    assert_eq!(json["widget_count"], 3);
    assert_eq!(json["overlay_count"], 4);

    let empty = presence_message(PresenceSnapshot::default());
    let json: Value = serde_json::to_value(&empty).unwrap();
    assert_eq!(json["type"], "presence");
    assert_eq!(json["dock"], false);
    assert_eq!(json["widget_count"], 0);
    assert_eq!(json["overlay_count"], 0);
}

#[tokio::test]
async fn complete_via_message_marks_entry_completed_once() {
    let state = test_state().await;

    let entry_id = setup_spinning(&state).await;
    let reply = handle_message(&state, WsClientMessage::Complete { entry_id }).await;
    assert!(matches!(reply, WsServerMessage::CompleteOk { entry_id: id } if id == entry_id));
    let entry = state
        .queue_service
        .get_by_id(entry_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(entry.status, QueueStatus::Completed);

    let reply = handle_message(&state, WsClientMessage::Complete { entry_id }).await;
    assert!(matches!(
        reply,
        WsServerMessage::CompleteErr { entry_id: id, error }
        if id == entry_id && !error.is_empty()
    ));
}

#[tokio::test]
async fn complete_ok_and_err_serialize_with_type_tag() {
    let ok = WsServerMessage::CompleteOk {
        entry_id: QueueEntryId::new(7),
    };
    let json: Value = serde_json::to_value(&ok).unwrap();
    assert_eq!(json["type"], "complete_ok");
    assert_eq!(json["entry_id"], 7);

    let err = WsServerMessage::CompleteErr {
        entry_id: QueueEntryId::new(7),
        error: "nope".to_string(),
    };
    let json: Value = serde_json::to_value(&err).unwrap();
    assert_eq!(json["type"], "complete_err");
    assert_eq!(json["error"], "nope");
}

#[tokio::test]
async fn public_projection_contains_only_public_spin_events() {
    let state = test_state().await;
    let entry = snapshot(7, "viewer");

    let started = started_event(entry.clone());
    let json: Value = serde_json::to_value(public_event(&started).unwrap()).unwrap();
    assert_eq!(json["type"], "spin_started");
    assert_eq!(json["entry_id"], 7);
    assert_eq!(json["slot_id"], 2);
    assert_eq!(json["slot_name"], "jackpot");
    assert_eq!(json["slot_rarity"], "legendary");
    assert_eq!(json["user_name"], "viewer");

    let completed = completed_event(entry.clone());
    let json: Value = serde_json::to_value(public_event(&completed).unwrap()).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"type": "spin_completed", "entry_id": 7})
    );

    let error = timed_out_event(entry);
    let json: Value = serde_json::to_value(public_event(&error).unwrap()).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"type": "spin_error", "entry_id": 7})
    );

    let internal = DomainEvent::RuleTriggered {
        rule_id: RuleId::new(1),
        rule_name: "spin".to_string(),
        action_id: ActionId::new(1),
        source: chat_event(),
    };
    assert!(public_event(&internal).is_none());
    assert!(
        public_event(&DomainEvent::Platform {
            event: chat_event()
        })
        .is_none()
    );
    let _ = state;
}

#[tokio::test]
async fn private_projection_delivers_queue_rule_and_action_events() {
    let state = test_state().await;
    let entry = snapshot(7, "viewer");

    let json: Value =
        serde_json::to_value(private_event(&state, &started_event(entry.clone())).unwrap())
            .unwrap();
    assert_eq!(json["type"], "queue_entry");
    assert_eq!(json["revision"], 5);
    assert_eq!(json["entry"]["id"], 7);
    assert_eq!(json["entry"]["status"], "Spinning");
    assert_eq!(json["entry"]["slot_name"], "jackpot");
    assert_eq!(json["spin"]["slot_id"], 2);
    assert_eq!(json["spin"]["slot_name"], "jackpot");
    assert_eq!(json["spin"]["slot_rarity"], "legendary");

    let json: Value =
        serde_json::to_value(private_event(&state, &completed_event(entry.clone())).unwrap())
            .unwrap();
    assert_eq!(json["entry"]["status"], "Completed");
    assert!(json["spin"].is_null());

    let json: Value =
        serde_json::to_value(private_event(&state, &timed_out_event(entry.clone())).unwrap())
            .unwrap();
    assert_eq!(json["entry"]["status"], "Error");

    let json: Value = serde_json::to_value(
        private_event(
            &state,
            &DomainEvent::RuleTriggered {
                rule_id: RuleId::new(3),
                rule_name: "spin".to_string(),
                action_id: ActionId::new(4),
                source: reward_event(),
            },
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "type": "rule_triggered",
            "rule_id": 3,
            "rule_name": "spin",
            "action_id": 4,
            "platform": 1,
            "user_name": "viewer"
        })
    );

    let json: Value = serde_json::to_value(
        private_event(
            &state,
            &DomainEvent::ActionFinished {
                action_id: ActionId::new(4),
                source: chat_event(),
                outcome: ActionOutcome::Failed {
                    message: "boom".to_string(),
                },
            },
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "type": "action_finished",
            "action_id": 4,
            "platform": 1,
            "event_id": "msg-1",
            "outcome": {"status": "failed", "error": "boom"}
        })
    );

    let chat: Value = serde_json::to_value(
        private_event(
            &state,
            &DomainEvent::Platform {
                event: chat_event(),
            },
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(chat["type"], "platform_event");
    assert_eq!(chat["event"]["kind"], "chat_message");
    assert_eq!(chat["event"]["text"], "hello");

    let reward: Value = serde_json::to_value(
        private_event(
            &state,
            &DomainEvent::Platform {
                event: reward_event(),
            },
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(reward["event"]["kind"], "reward_redemption");
    assert_eq!(reward["event"]["reward_cost"], 500);
}

#[tokio::test]
async fn private_projection_serializes_queue_statuses_and_purge() {
    let state = test_state().await;
    let entry = snapshot(9, "viewer");

    let enqueued: Value = serde_json::to_value(
        private_event(
            &state,
            &DomainEvent::Queue(QueueEvent::Enqueued {
                entry: entry.clone(),
                revision: QueueRevision::new(1),
            }),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(enqueued["entry"]["status"], "Pending");

    let cancelled: Value = serde_json::to_value(
        private_event(
            &state,
            &DomainEvent::Queue(QueueEvent::Cancelled {
                entry: entry.clone(),
                revision: QueueRevision::new(2),
            }),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(cancelled["entry"]["status"], "Cancelled");

    let purged: Value = serde_json::to_value(
        private_event(
            &state,
            &DomainEvent::Queue(QueueEvent::Purged {
                entry_ids: vec![QueueEntryId::new(7), QueueEntryId::new(9)],
                revision: QueueRevision::new(8),
            }),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        purged,
        serde_json::json!({
            "type": "queue_purged",
            "entry_ids": [7, 9],
            "revision": 8
        })
    );
}

#[test]
fn private_protocol_carries_no_private_spin_messages() {
    let message = WsServerMessage::QueueEntry {
        entry: QueueEntryResponse::from_snapshot(
            &snapshot(1, "viewer"),
            QueueStatus::Spinning,
            Some("jackpot".to_string()),
        ),
        spin: Some(WsSpinInfo {
            slot_id: RouletteSlotId::new(2),
            slot_name: "jackpot".to_string(),
            slot_rarity: "legendary".to_string(),
        }),
        revision: 1,
    };
    let json: Value = serde_json::to_value(&message).unwrap();
    assert_eq!(json["type"], "queue_entry");

    let _ = WsActionOutcome::Succeeded;
    let _ = WsPlatformEvent::ChatMessage {
        user_name: "viewer".to_string(),
        text: "hello".to_string(),
    };
}

#[test]
fn public_protocol_has_no_command_or_presence_variants() {
    let _: PublicWsServerMessage = PublicWsServerMessage::SpinCompleted {
        entry_id: QueueEntryId::new(1),
    };
    let entry = snapshot(1, "viewer");
    let completed = completed_event(entry.clone());
    let error = timed_out_event(entry);
    let messages = [
        serde_json::to_value(public_event(&completed).unwrap()).unwrap(),
        serde_json::to_value(public_event(&error).unwrap()).unwrap(),
    ];
    for message in messages {
        let kind = message["type"].as_str().unwrap();
        assert!(
            kind.starts_with("spin_"),
            "unexpected public message: {kind}"
        );
    }
}
