//! **The record beside a replay's first** (Spec 7.16; migration `0093`):
//! the run and the last turn that is fed, the second trace's name, and the
//! stream's size and digest, written after the ask's first record and before
//! its frame. It holds no word of the stream.

use crate::replay_stream::Stream;
use crate::store::Store;
use crate::store::key::AgentId;

/// One ask's record, as it is written.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ReplayAskRecord {
    pub first_record: String,
    pub person_id: String,
    pub source_session: String,
    pub source_run: String,
    pub source_through: i64,
    pub session: String,
    pub bytes: i64,
    pub sha256: String,
}

impl Store {
    /// **An ask's record**, beside its first: refused by the store's checks
    /// where a member is out of the contract's range.
    pub async fn record_replay_ask(
        &self,
        first: &str,
        agent: &AgentId,
        person_id: &str,
        stream: &Stream,
    ) -> anyhow::Result<()> {
        sqlx::query(
            "INSERT INTO replay_ask (first_record, agent_id, person_id, source_session, \
             source_run, source_through, session, bytes, sha256) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person_id)
        .bind(&stream.source.session)
        .bind(&stream.source.run)
        .bind(i64::try_from(stream.source.through)?)
        .bind(&stream.session)
        .bind(i64::try_from(stream.bytes())?)
        .bind(&stream.sha256)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The replays asked of an agent, the latest first.
    pub async fn replay_asks(&self, agent: &AgentId) -> anyhow::Result<Vec<ReplayAskRecord>> {
        let rows = sqlx::query_as(
            "SELECT first_record, person_id, source_session, source_run, source_through, \
             session, bytes, sha256 FROM replay_ask WHERE agent_id = $1 \
             ORDER BY asked_at DESC, first_record",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }
}
