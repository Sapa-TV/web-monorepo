use std::collections::HashMap;
use std::sync::Arc;

use strum::IntoDiscriminant;
use tokio::sync::{broadcast, mpsc};

use crate::actions::event::ActionEvent;
use crate::actions::service::ActionService;
use crate::error::RuleServiceError;
use crate::events::{DomainEvent, DomainEventPublisher};
use crate::rules::service::RuleService;
use model::actions::ActionId;
use model::actions::action::Action;
use model::actions::repository::ActionRepository;
use model::event::{PlatformEvent, PlatformEventPayload, RuleTrigger};
use model::platform::PlatformId;
use model::rules::repository::RuleRepository;
use model::rules::rule::{
    MessageConditions, MessageMatcher, RewardConditions, Rule, RuleConditions,
};

#[non_exhaustive]
pub struct RuleEngine<R, A>
where
    R: RuleRepository,
    A: ActionRepository,
{
    rules: Arc<RuleService<R, A>>,
    actions: Arc<ActionService<A>>,
    events: Arc<dyn DomainEventPublisher>,
}

#[non_exhaustive]
struct ActiveRules {
    by_trigger: HashMap<RuleTrigger, Vec<CompiledRule>>,
}

struct CompiledRule {
    rule: Rule,
    action: Arc<Action>,
}

impl<R, A> RuleEngine<R, A>
where
    R: RuleRepository,
    A: ActionRepository,
{
    pub fn new(
        rules: Arc<RuleService<R, A>>,
        actions: Arc<ActionService<A>>,
        events: Arc<dyn DomainEventPublisher>,
    ) -> Self {
        Self {
            rules,
            actions,
            events,
        }
    }

    pub async fn run(
        &self,
        mut rx: broadcast::Receiver<Arc<PlatformEvent>>,
        tx: mpsc::Sender<ActionEvent>,
    ) {
        let mut rule_lifecycle = self.rules.subscribe_lifecycle();
        let mut action_lifecycle = self.actions.subscribe_lifecycle();
        let mut active: Option<ActiveRules> = None;

        loop {
            if active.is_none() {
                match self.reload().await {
                    Ok(loaded) => active = Some(loaded),
                    Err(e) => tracing::warn!("rule engine reload failed: {e}"),
                }
            }

            tokio::select! {
                _ = rule_lifecycle.changed() => { active = None; }
                _ = action_lifecycle.changed() => { active = None; }
                event = rx.recv() => {
                    match event {
                        Ok(event) => {
                            if let Some(active) = &active {
                                self.process(&tx, &event, active).await;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(skipped)) => {
                            tracing::warn!("rule engine lagged, skipped {skipped} events");
                        }
                        Err(broadcast::error::RecvError::Closed) => return,
                    }
                }
            }
        }
    }

    async fn reload(&self) -> Result<ActiveRules, RuleServiceError> {
        let (rules, actions) = tokio::try_join!(self.rules.enabled_rules(), async {
            self.actions.list().await.map_err(RuleServiceError::from)
        })?;
        let actions: HashMap<ActionId, Arc<Action>> = actions
            .into_iter()
            .filter(|action| action.enabled)
            .map(|action| (action.id, Arc::new(action)))
            .collect();
        let mut by_trigger: HashMap<RuleTrigger, Vec<CompiledRule>> = HashMap::new();
        for rule in rules {
            let Some(action) = actions.get(&rule.action_id) else {
                continue;
            };
            by_trigger
                .entry(rule.trigger)
                .or_default()
                .push(CompiledRule {
                    rule,
                    action: Arc::clone(action),
                });
        }
        Ok(ActiveRules { by_trigger })
    }

    async fn process(
        &self,
        tx: &mpsc::Sender<ActionEvent>,
        event: &Arc<PlatformEvent>,
        active: &ActiveRules,
    ) {
        let trigger = event.payload.discriminant();
        let Some(rules) = active.by_trigger.get(&trigger) else {
            return;
        };
        for compiled in rules {
            if !conditions_match(&compiled.rule.conditions, &event.payload, event.platform) {
                continue;
            }
            let action_event =
                ActionEvent::from_action(Arc::clone(&compiled.action), Arc::clone(event));
            if tx.send(action_event).await.is_err() {
                tracing::warn!("rule engine: action bus closed, stopping");
                return;
            }
            self.events.publish(DomainEvent::RuleTriggered {
                rule_id: compiled.rule.id,
                rule_name: compiled.rule.name.clone(),
                action_id: compiled.action.id,
                source: Arc::clone(event),
            });
        }
    }
}

pub fn conditions_match(
    conditions: &RuleConditions,
    payload: &PlatformEventPayload,
    platform: PlatformId,
) -> bool {
    match (conditions, payload) {
        (
            RuleConditions::ChatMessage(MessageConditions {
                matcher, pattern, ..
            }),
            PlatformEventPayload::ChatMessage(msg),
        ) => {
            let Some(pattern) = pattern else {
                return false;
            };
            match matcher {
                MessageMatcher::Contains => msg.text.contains(pattern),
                MessageMatcher::StartsWith => msg.text.starts_with(pattern),
                MessageMatcher::Equals => msg.text == *pattern,
                MessageMatcher::EndsWith => msg.text.ends_with(pattern),
                _ => false,
            }
        }
        (
            RuleConditions::RewardRedemption(RewardConditions {
                reward_ids,
                platform: rule_platform,
                ..
            }),
            PlatformEventPayload::RewardRedemption(red),
        ) => {
            rule_platform.is_none_or(|p| p == platform)
                && (reward_ids.is_empty() || reward_ids.contains(&red.reward_id))
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "engine.test.rs"]
mod tests;
