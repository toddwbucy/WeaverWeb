//! **The drawn cards, read only** (Spec 6.3, migration `0049`). A person
//! once drew an object's card on the Loop page's board before any Python
//! existed: its flow symbol, its ends and its legs, one row per version of a
//! name, never changed or removed. The board is gone and nothing draws a
//! card any more; what was drawn is still read. The card is [`Card`], the
//! object's own grammar.
//!
//! **A drawn card stands until an object of its name is saved**: the read
//! ([`Store::sketch_heads`]) leaves out every name an object version of the
//! agent bears, since the object's card changes with the object's versions.

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::store::loop_object::Card;
use crate::store::{AgentId, Store};

/// A stored version of a drawn card, as a page reads it.
#[derive(Debug, Clone)]
pub struct Sketch {
    pub sketch_id: String,
    pub name: String,
    pub version: i32,
    pub card: Card,
    pub card_sha256: String,
    /// The name of the person who saved it.
    pub saved_by: String,
    pub saved_at: DateTime<Utc>,
}

impl Store {
    /// **The agent's drawn cards at their heads**, each name's latest
    /// version, by name, leaving out every name an object version of the
    /// agent bears and every step removed (migration `0060`), whose latest
    /// removal act is a removal.
    pub async fn sketch_heads(&self, agent: &AgentId) -> anyhow::Result<Vec<Sketch>> {
        let rows = sqlx::query(
            "SELECT DISTINCT ON (s.name) s.sketch_id, s.name, s.version, s.card, s.card_sha256, \
             p.name AS saved_by, s.saved_at \
             FROM loop_sketch s JOIN person p ON p.person_id = s.saved_by \
             WHERE s.agent_id = $1 AND NOT EXISTS ( \
               SELECT 1 FROM loop_object o WHERE o.agent_id = s.agent_id AND o.name = s.name) \
             AND coalesce((SELECT r.act FROM loop_removal r WHERE r.agent_id = s.agent_id \
               AND r.kind = 'step' AND r.target = s.name ORDER BY r.seq DESC LIMIT 1), \
               'restored') <> 'removed' \
             ORDER BY s.name, s.version DESC",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|r| {
                let card: String = r.get("card");
                Ok(Sketch {
                    sketch_id: r.get("sketch_id"),
                    name: r.get("name"),
                    version: r.get("version"),
                    card: Card::parse(&card)
                        .map_err(|e| anyhow::anyhow!("a stored drawn card: {e}"))?,
                    card_sha256: r.get("card_sha256"),
                    saved_by: r.get("saved_by"),
                    saved_at: r.get("saved_at"),
                })
            })
            .collect()
    }

    /// **Whether an object version of the agent bears the name.**
    pub async fn object_named(&self, agent: &AgentId, name: &str) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM loop_object WHERE agent_id = $1 AND name = $2)",
        )
        .bind(agent.as_str())
        .bind(name)
        .fetch_one(&self.pool)
        .await?)
    }
}
