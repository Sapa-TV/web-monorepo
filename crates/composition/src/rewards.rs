use std::collections::HashSet;

use http::StatusCode;
use twitch_api::helix::points::CustomReward;
use vk_video_live::api;

use crate::state::AppState;
use model::platform::PlatformId;

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct RewardListing {
    pub id: String,
    pub platform: PlatformId,
    pub title: String,
    pub cost: u64,
    pub is_enabled: bool,
    pub is_paused: bool,
    pub used_in_rules: bool,
}

impl RewardListing {
    fn from_twitch(reward: CustomReward, used: &HashSet<String>) -> Self {
        let id = reward.id.to_string();
        Self {
            used_in_rules: used.contains(&id),
            id,
            platform: PlatformId::TWITCH,
            title: reward.title,
            cost: reward.cost as u64,
            is_enabled: reward.is_enabled,
            is_paused: reward.is_paused,
        }
    }

    fn from_vk_video_live(reward: api::RewardInfo, used: &HashSet<String>) -> Self {
        Self {
            used_in_rules: used.contains(&reward.id),
            id: reward.id,
            platform: PlatformId::VK_VIDEO_LIVE,
            title: reward.name,
            cost: reward.price,
            is_enabled: !reward.is_disabled,
            is_paused: false,
        }
    }
}

pub async fn list(state: &AppState) -> Result<Vec<RewardListing>, StatusCode> {
    let (used, twitch_rewards, vk_video_live_rewards) = tokio::join!(
        state.rule_service.referenced_reward_ids(),
        twitch_rewards(state),
        vk_video_live_rewards(state),
    );
    let used = used.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let twitch_rewards = twitch_rewards?;
    let vk_video_live_rewards = vk_video_live_rewards?;
    let mut listings = twitch_rewards
        .into_iter()
        .map(|reward| RewardListing::from_twitch(reward, &used))
        .collect::<Vec<_>>();
    listings.extend(
        vk_video_live_rewards
            .into_iter()
            .map(|reward| RewardListing::from_vk_video_live(reward, &used)),
    );
    Ok(listings)
}

async fn twitch_rewards(state: &AppState) -> Result<Vec<CustomReward>, StatusCode> {
    let Some(twitch) = state.twitch_ingress_auth.as_ref() else {
        return Ok(Vec::new());
    };
    twitch.custom_rewards().await.map_err(|e| e.status_code())
}

async fn vk_video_live_rewards(state: &AppState) -> Result<Vec<api::RewardInfo>, StatusCode> {
    let Some(vk_video_live) = state.vk_video_live_ingress_auth.as_ref() else {
        return Ok(Vec::new());
    };
    let auth = match vk_video_live.authorized().await {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            tracing::warn!("vk video live rewards skipped: credentials not configured");
            return Ok(Vec::new());
        }
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };
    api::rewards(vk_video_live.transport(), &auth.bearer, &auth.channel_url)
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)
}
