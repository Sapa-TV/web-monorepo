use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

use crate::{db_uint, map_err, parse_db_enum, parse_db_json};
use model::actions::ActionId;
use model::error::RepositoryError;
use model::event::RuleTrigger;
use model::rules::repository::RuleRepository;
use model::rules::rule::{Rule, RuleConditions, RuleId};

#[non_exhaustive]
pub struct SqliteRuleRepository {
    pool: SqlitePool,
}

impl SqliteRuleRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn trigger_to_str(trigger: RuleTrigger) -> &'static str {
    <&'static str>::from(&trigger)
}

struct RuleRow {
    id: i64,
    name: String,
    enabled: bool,
    trigger_kind: String,
    conditions: String,
    action_id: i64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<RuleRow> for Rule {
    type Error = RepositoryError;

    fn try_from(row: RuleRow) -> Result<Self, Self::Error> {
        Ok(Self::new(
            RuleId::new(db_uint(row.id, "rule id")?),
            row.name,
            row.enabled,
            parse_db_enum(&row.trigger_kind, "rule trigger")?,
            parse_db_json(&row.conditions, "rule conditions")?,
            ActionId::new(db_uint(row.action_id, "rule action id")?),
            row.created_at,
            row.updated_at,
        ))
    }
}

impl RuleRepository for SqliteRuleRepository {
    async fn create(
        &self,
        name: &str,
        enabled: bool,
        trigger: RuleTrigger,
        conditions: RuleConditions,
        action_id: ActionId,
    ) -> Result<Rule, RepositoryError> {
        let now = Utc::now();
        let conditions_json = serde_json::to_string(&conditions).map_err(|e| {
            RepositoryError::Database(format!("serialize rule conditions failed: {e}"))
        })?;
        let row = sqlx::query!(
            "INSERT INTO rules (name, enabled, trigger_kind, conditions, action_id, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             RETURNING id AS \"id!: i64\"",
            name,
            enabled,
            trigger_to_str(trigger),
            conditions_json,
            action_id.get(),
            now,
            now
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(Rule::new(
            RuleId::new(db_uint(row.id, "rule id")?),
            name.to_string(),
            enabled,
            trigger,
            conditions,
            action_id,
            now,
            now,
        ))
    }

    async fn get_by_id(&self, id: RuleId) -> Result<Option<Rule>, RepositoryError> {
        let row = sqlx::query_as!(
            RuleRow,
            r#"SELECT id AS "id!: i64", name, enabled AS "enabled: bool", trigger_kind, conditions, action_id AS "action_id!: i64", created_at AS "created_at: DateTime<Utc>", updated_at AS "updated_at: DateTime<Utc>"
               FROM rules WHERE id = ?"#,
            id.get()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        match row {
            Some(row) => Ok(Some(Rule::try_from(row)?)),
            None => Ok(None),
        }
    }

    async fn list(&self) -> Result<Vec<Rule>, RepositoryError> {
        let rows = sqlx::query_as!(
            RuleRow,
            r#"SELECT id AS "id!: i64", name, enabled AS "enabled: bool", trigger_kind, conditions, action_id AS "action_id!: i64", created_at AS "created_at: DateTime<Utc>", updated_at AS "updated_at: DateTime<Utc>"
               FROM rules ORDER BY id"#
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_err)?;
        rows.into_iter()
            .map(Rule::try_from)
            .collect::<Result<Vec<_>, _>>()
    }

    async fn update(&self, rule: Rule) -> Result<Option<Rule>, RepositoryError> {
        let now = Utc::now();
        let conditions_json = serde_json::to_string(&rule.conditions).map_err(|e| {
            RepositoryError::Database(format!("serialize rule conditions failed: {e}"))
        })?;
        let row = sqlx::query!(
            r#"UPDATE rules SET name = ?1, enabled = ?2, trigger_kind = ?3, conditions = ?4, action_id = ?5, updated_at = ?6
               WHERE id = ?7
               RETURNING created_at AS "created_at: DateTime<Utc>""#,
            rule.name,
            rule.enabled,
            trigger_to_str(rule.trigger),
            conditions_json,
            rule.action_id.get(),
            now,
            rule.id.get()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(row.map(|row| {
            Rule::new(
                rule.id,
                rule.name.clone(),
                rule.enabled,
                rule.trigger,
                rule.conditions.clone(),
                rule.action_id,
                row.created_at,
                now,
            )
        }))
    }

    async fn delete(&self, id: RuleId) -> Result<bool, RepositoryError> {
        let result = sqlx::query!("DELETE FROM rules WHERE id = ?", id.get())
            .execute(&self.pool)
            .await
            .map_err(map_err)?;
        Ok(result.rows_affected() > 0)
    }
}

#[cfg(test)]
#[path = "rule.test.rs"]
mod tests;
