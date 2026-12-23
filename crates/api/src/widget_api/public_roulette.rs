use axum::Json;
use axum::extract::State;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::error::api::ApiError;
use crate::widget_api::protocol::{
    PublicRouletteRarityResponse, PublicRouletteResponse, PublicRouletteSlotResponse,
};
use composition::state::AppState;

#[utoipa::path(
    get,
    path = "/public/roulette",
    tag = "roulette",
    responses(
        (status = 200, description = "Public roulette display data", body = PublicRouletteResponse)
    )
)]
pub async fn get_public_roulette(
    State(state): State<AppState>,
) -> Result<Json<PublicRouletteResponse>, ApiError> {
    let slots = state
        .slot_service
        .get_slots()
        .into_iter()
        .map(|slot| {
            PublicRouletteSlotResponse::new(slot.id, slot.name, slot.rarity_id, slot.weight)
        })
        .collect();
    let rarities = state
        .rarity_service
        .get_all()
        .into_iter()
        .map(|rarity| PublicRouletteRarityResponse::new(rarity.id, rarity.image, rarity.color))
        .collect();
    Ok(Json(PublicRouletteResponse::new(slots, rarities)))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(get_public_roulette))
}

#[cfg(test)]
#[path = "public_roulette.test.rs"]
mod tests;
