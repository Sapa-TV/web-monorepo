use serde_json::Value;

use crate::test_fixtures::test_state;
use crate::widget_api::protocol::{
    PublicWsServerMessage, WsAuthRole, WsClientMessage, WsServerMessage,
};
use crate::widget_api::ws::{handle_message, presence_message, private_event, public_event};
use composition::presence::PresenceSnapshot;
use composition::state::AppState;
use domain::queue::events::SpinEvent;
use domain::roulette::slot_service::{RouletteSlot, RouletteSlotId};
use model::queue::entry::{QueueEntryId, QueueStatus};
use model::roulette::rarity::{Rarity, RarityId};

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

#[test]
fn public_projection_contains_only_public_spin_events() {
    let started = SpinEvent::Started {
        entry_id: QueueEntryId::new(7),
        slot_id: RouletteSlotId::new(2),
        slot_name: "jackpot".to_string(),
        slot_rarity: "legendary".to_string(),
        user_name: "viewer".to_string(),
    };
    let json: Value = serde_json::to_value(public_event(&started).unwrap()).unwrap();
    assert_eq!(json["type"], "spin_started");
    assert_eq!(json["entry_id"], 7);
    assert_eq!(json["slot_id"], 2);
    assert_eq!(json["slot_name"], "jackpot");
    assert_eq!(json["slot_rarity"], "legendary");
    assert_eq!(json["user_name"], "viewer");

    let completed = SpinEvent::Completed {
        entry_id: QueueEntryId::new(7),
    };
    let json: Value = serde_json::to_value(public_event(&completed).unwrap()).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"type": "spin_completed", "entry_id": 7})
    );

    let error = SpinEvent::Error {
        entry_id: QueueEntryId::new(7),
    };
    let json: Value = serde_json::to_value(public_event(&error).unwrap()).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"type": "spin_error", "entry_id": 7})
    );
}

#[test]
fn private_projection_includes_private_spin_events() {
    let started = SpinEvent::Started {
        entry_id: QueueEntryId::new(7),
        slot_id: RouletteSlotId::new(2),
        slot_name: "jackpot".to_string(),
        slot_rarity: "legendary".to_string(),
        user_name: "viewer".to_string(),
    };
    let json: Value = serde_json::to_value(private_event(&started)).unwrap();
    assert_eq!(json["type"], "spin_started");
    assert_eq!(json["entry_id"], 7);

    let completed = SpinEvent::Completed {
        entry_id: QueueEntryId::new(7),
    };
    let json: Value = serde_json::to_value(private_event(&completed)).unwrap();
    assert_eq!(json["type"], "spin_completed");

    let error = SpinEvent::Error {
        entry_id: QueueEntryId::new(7),
    };
    let json: Value = serde_json::to_value(private_event(&error)).unwrap();
    assert_eq!(json["type"], "spin_error");
}

#[test]
fn public_protocol_has_no_command_or_presence_variants() {
    let _: PublicWsServerMessage = PublicWsServerMessage::SpinCompleted {
        entry_id: QueueEntryId::new(1),
    };
    let messages = [
        serde_json::to_value(public_event(&SpinEvent::Completed {
            entry_id: QueueEntryId::new(1),
        }))
        .unwrap(),
        serde_json::to_value(public_event(&SpinEvent::Error {
            entry_id: QueueEntryId::new(1),
        }))
        .unwrap(),
    ];
    for message in messages {
        let kind = message["type"].as_str().unwrap();
        assert!(
            kind.starts_with("spin_"),
            "unexpected public message: {kind}"
        );
    }
}
