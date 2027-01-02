//! **The records beside a seed's and a named restore's first** (Spec 7.5,
//! 2.13; migration `0051`): a seed's digest and length in bytes, and the
//! save point a named restore asked for, each written after the ask's first
//! record and before its frame. Never the prompt's text, which the agent
//! keeps and the prompt box reads back from it.

use crate::store::Store;
use crate::store::key::AgentId;

impl Store {
    /// **A seed's record**, beside its first: refused by the store's checks
    /// where an identity, the digest or the length is of another shape.
    pub async fn record_prompt_install(
        &self,
        first: &str,
        agent: &AgentId,
        person_id: &str,
        sha256: &str,
        bytes: usize,
    ) -> anyhow::Result<()> {
        let bytes = i32::try_from(bytes)?;
        sqlx::query(
            "INSERT INTO prompt_install (first_record, agent_id, person_id, sha256, bytes) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person_id)
        .bind(sha256)
        .bind(bytes)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **A named restore's record**, beside its first: refused by the
    /// store's checks where an identity or the save point is of another
    /// shape.
    pub async fn record_restore_named(
        &self,
        first: &str,
        agent: &AgentId,
        person_id: &str,
        save_point: &str,
    ) -> anyhow::Result<()> {
        sqlx::query(
            "INSERT INTO restore_named (first_record, agent_id, person_id, save_point) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person_id)
        .bind(save_point)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
