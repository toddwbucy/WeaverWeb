//! **An install's record beside its first** (Spec 7.4, 2.13; migration
//! `0041`): the saved version an `install_loop` installs, its digest and its
//! size, written after the ask's first record and before its frame. Never
//! the wire file's text.

use crate::store::Store;
use crate::store::key::AgentId;

/// One install's record, as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopInstallRecord {
    pub first_record: String,
    pub agent_id: String,
    pub person_id: String,
    pub loop_id: String,
    pub sha256: String,
    pub bytes: i32,
}

impl Store {
    /// **The install's record**, beside its first: refused by the store's
    /// checks where an identity, the digest or the size is of another shape.
    pub async fn record_loop_install(
        &self,
        first: &str,
        agent: &AgentId,
        person_id: &str,
        loop_id: &str,
        sha256: &str,
        bytes: usize,
    ) -> anyhow::Result<()> {
        let bytes = i32::try_from(bytes)?;
        sqlx::query(
            "INSERT INTO loop_install (first_record, agent_id, person_id, loop_id, sha256, bytes) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person_id)
        .bind(loop_id)
        .bind(sha256)
        .bind(bytes)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The install records an agent holds, oldest first.
    pub async fn loop_installs(&self, agent: &AgentId) -> anyhow::Result<Vec<LoopInstallRecord>> {
        let rows: Vec<(String, String, String, String, String, i32)> = sqlx::query_as(
            "SELECT first_record, agent_id, person_id, loop_id, sha256, bytes \
             FROM loop_install WHERE agent_id = $1 ORDER BY asked_at, first_record",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(first_record, agent_id, person_id, loop_id, sha256, bytes)| LoopInstallRecord {
                    first_record,
                    agent_id,
                    person_id,
                    loop_id,
                    sha256,
                    bytes,
                },
            )
            .collect())
    }
}
