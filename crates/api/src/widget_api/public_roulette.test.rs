use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use serde_json::Value;
use tower::ServiceExt;

use crate::test_fixtures::{test_router, test_state};
use domain::roulette::slot_service::{RouletteSlot, RouletteSlotId};
use model::roulette::rarity::{Rarity, RarityId};

#[tokio::test]
async fn public_roulette_exposes_display_catalog_without_access_key() {
    let state = test_state().await;
    let rarity = state
        .rarity_service
        .save(Rarity::new(
            RarityId::new(1),
            "legendary",
            "Legendary",
            "legendary.png",
            "#ffd700",
        ))
        .await
        .unwrap();
    let slot = state
        .slot_service
        .add_slot(RouletteSlot::new(
            RouletteSlotId::new(2),
            "jackpot",
            rarity.id,
            7,
            "enqueue_roulette",
        ))
        .await
        .unwrap();
    let app = test_router(state);

    let response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/wapi/public/roulette")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();

    let slots = body["slots"].as_array().unwrap();
    let exposed = slots
        .iter()
        .find(|item| item["name"] == "jackpot")
        .expect("public catalog contains the saved slot");
    assert_eq!(
        exposed,
        &serde_json::json!({
            "id": slot.id.get(),
            "name": "jackpot",
            "rarity_id": rarity.id.get(),
            "weight": 7,
        })
    );
    assert!(
        slots
            .iter()
            .all(|item| item.get("action").is_none() && item.get("id").is_some())
    );

    let rarities = body["rarities"].as_array().unwrap();
    let exposed_rarity = rarities
        .iter()
        .find(|item| item["id"] == rarity.id.get())
        .expect("public catalog contains the saved rarity");
    assert_eq!(
        exposed_rarity,
        &serde_json::json!({
            "id": rarity.id.get(),
            "image": "legendary.png",
            "color": "#ffd700",
        })
    );
    assert!(
        rarities
            .iter()
            .all(|item| item.get("display_name").is_none() && item.get("name").is_none())
    );
}
