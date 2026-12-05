//! **The records beside a seed's and a named restore's first** (Spec 7.5,
//! 2.13; migration `0051`): a seed's digest and length in bytes, and the
//! save point a named restore asked for, each written after the ask's first
//! record and before its frame. Never the prompt's text, which the agent
//! keeps and the Loop page reads back from it.

use crate::store::Store;
use crate::store::key::AgentId;

/// One seed's record, as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptInstallRecord {
    pub first_record: String,
    pub agent_id: String,
    pub person_id: String,
    pub sha256: String,
    pub bytes: i32,
}

/// One named restore's record, as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreNamedRecord {
    pub first_record: String,
    pub agent_id: String,
    pub person_id: String,
    pub save_point: String,
}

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

    /// The seed records an agent holds, oldest first.
    pub async fn prompt_installs(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<Vec<PromptInstallRecord>> {
        let rows: Vec<(String, String, String, String, i32)> = sqlx::query_as(
            "SELECT first_record, agent_id, person_id, sha256, bytes \
             FROM prompt_install WHERE agent_id = $1 ORDER BY asked_at, first_record",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(first_record, agent_id, person_id, sha256, bytes)| PromptInstallRecord {
                    first_record,
                    agent_id,
                    person_id,
                    sha256,
                    bytes,
                },
            )
            .collect())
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

    /// The named restores' records an agent holds, oldest first.
    pub async fn restores_named(&self, agent: &AgentId) -> anyhow::Result<Vec<RestoreNamedRecord>> {
        let rows: Vec<(String, String, String, String)> = sqlx::query_as(
            "SELECT first_record, agent_id, person_id, save_point \
             FROM restore_named WHERE agent_id = $1 ORDER BY asked_at, first_record",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(first_record, agent_id, person_id, save_point)| RestoreNamedRecord {
                    first_record,
                    agent_id,
                    person_id,
                    save_point,
                },
            )
            .collect())
    }
}
