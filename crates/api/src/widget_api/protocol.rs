use model::actions::ActionId;
use model::platform::PlatformId;
use model::queue::entry::QueueEntryId;
use model::roulette::rarity::RarityId;
use model::roulette::slot::RouletteSlotId;
use model::rules::rule::RuleId;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::widget_api::queue::QueueEntryResponse;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum WsAuthRole {
    Dock,
    Widget,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(tag = "type")]
pub enum WsClientMessage {
    #[serde(rename = "auth")]
    Auth { token: String, role: WsAuthRole },
    #[serde(rename = "complete")]
    Complete { entry_id: QueueEntryId },
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "type")]
pub enum PublicWsServerMessage {
    #[serde(rename = "spin_started")]
    SpinStarted {
        entry_id: QueueEntryId,
        slot_id: RouletteSlotId,
        slot_name: String,
        slot_rarity: String,
        user_name: String,
    },
    #[serde(rename = "spin_completed")]
    SpinCompleted { entry_id: QueueEntryId },
    #[serde(rename = "spin_error")]
    SpinError { entry_id: QueueEntryId },
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "type")]
pub enum WsServerMessage {
    #[serde(rename = "auth_ok")]
    AuthOk,
    #[serde(rename = "auth_err")]
    AuthErr,
    #[serde(rename = "complete_ok")]
    CompleteOk { entry_id: QueueEntryId },
    #[serde(rename = "complete_err")]
    CompleteErr {
        entry_id: QueueEntryId,
        error: String,
    },
    #[serde(rename = "presence")]
    Presence {
        dock: bool,
        widget_count: usize,
        overlay_count: usize,
    },
    #[serde(rename = "queue_entry")]
    QueueEntry {
        entry: QueueEntryResponse,
        spin: Option<WsSpinInfo>,
        revision: u64,
    },
    #[serde(rename = "queue_purged")]
    QueuePurged {
        entry_ids: Vec<QueueEntryId>,
        revision: u64,
    },
    #[serde(rename = "rule_triggered")]
    RuleTriggered {
        rule_id: RuleId,
        rule_name: String,
        action_id: ActionId,
        platform: PlatformId,
        user_name: String,
    },
    #[serde(rename = "action_finished")]
    ActionFinished {
        action_id: ActionId,
        platform: PlatformId,
        event_id: String,
        outcome: WsActionOutcome,
    },
    #[serde(rename = "platform_event")]
    PlatformEvent {
        platform: PlatformId,
        event_id: String,
        event: WsPlatformEvent,
    },
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WsSpinInfo {
    pub slot_id: RouletteSlotId,
    pub slot_name: String,
    pub slot_rarity: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum WsActionOutcome {
    Succeeded,
    Failed { error: String },
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WsPlatformEvent {
    ChatMessage {
        user_name: String,
        text: String,
    },
    RewardRedemption {
        user_name: String,
        reward_title: String,
        reward_cost: i64,
    },
}

#[derive(Debug, Serialize, ToSchema)]
#[non_exhaustive]
pub struct PublicRouletteSlotResponse {
    pub id: RouletteSlotId,
    pub name: String,
    pub rarity_id: RarityId,
    pub weight: u64,
    #[serde(skip)]
    _sealed: (),
}

impl PublicRouletteSlotResponse {
    pub fn new(id: RouletteSlotId, name: String, rarity_id: RarityId, weight: u64) -> Self {
        Self {
            id,
            name,
            rarity_id,
            weight,
            _sealed: (),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[non_exhaustive]
pub struct PublicRouletteRarityResponse {
    pub id: RarityId,
    pub image: String,
    pub color: String,
    #[serde(skip)]
    _sealed: (),
}

impl PublicRouletteRarityResponse {
    pub fn new(id: RarityId, image: String, color: String) -> Self {
        Self {
            id,
            image,
            color,
            _sealed: (),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[non_exhaustive]
pub struct PublicRouletteResponse {
    pub slots: Vec<PublicRouletteSlotResponse>,
    pub rarities: Vec<PublicRouletteRarityResponse>,
    #[serde(skip)]
    _sealed: (),
}

impl PublicRouletteResponse {
    pub fn new(
        slots: Vec<PublicRouletteSlotResponse>,
        rarities: Vec<PublicRouletteRarityResponse>,
    ) -> Self {
        Self {
            slots,
            rarities,
            _sealed: (),
        }
    }
}
