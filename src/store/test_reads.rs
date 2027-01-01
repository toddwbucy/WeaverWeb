//! **What the tests read back** of what an ask, an install or a setup wrote. No
//! page reads these, so they stand with the tests and not in the store.

use crate::store::setup_ask::setup_reports_on;
use crate::store::state::{Draft, draft_of};
use crate::store::{AgentId, Store};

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

/// One answer's record, as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldAnswerRecord {
    pub first_record: String,
    pub agent_id: String,
    pub person_id: String,
    pub line: String,
    pub run: String,
    pub turn: String,
}

impl Store {
    /// The loops' removals an agent holds, oldest first: each first record
    /// and the name.
    pub async fn loop_removals(&self, agent: &AgentId) -> anyhow::Result<Vec<(String, String)>> {
        Ok(sqlx::query_as(
            "SELECT first_record, name FROM laid_loop_removal WHERE agent_id = $1 \
             ORDER BY asked_at, first_record",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?)
    }

    /// The tables' installs an agent holds, oldest first: each first
    /// record, the version laid and the tables sent, in their order.
    pub async fn tables_installs(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<Vec<(String, String, Vec<String>)>> {
        let rows: Vec<(String, String, Vec<String>)> = sqlx::query_as(
            "SELECT t.first_record, t.laid_version_id, \
             array_agg(e.table_name ORDER BY e.ordinal) \
             FROM tables_install t JOIN tables_install_entry e USING (first_record) \
             WHERE t.agent_id = $1 GROUP BY t.first_record, t.laid_version_id, t.asked_at \
             ORDER BY t.asked_at, t.first_record",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// **Each install's loop and cap as recorded**, oldest first: the first
    /// record, and the name and cap, `default` and 8 where the row names
    /// neither, as every install before version 10 laid (migration
    /// `0079`).
    pub async fn loop_install_names(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<Vec<(String, String, u64)>> {
        let rows: Vec<(String, Option<String>, Option<i32>)> = sqlx::query_as(
            "SELECT first_record, name, max_decodes FROM loop_install WHERE agent_id = $1 \
             ORDER BY asked_at, first_record",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(first, name, cap)| {
                Ok((
                    first,
                    name.unwrap_or_else(|| crate::link::admin_service::DEFAULT_LOOP.to_owned()),
                    match cap {
                        Some(cap) => u64::try_from(cap)?,
                        None => 8,
                    },
                ))
            })
            .collect()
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

    /// The answers' records an agent holds, oldest first.
    pub async fn held_answers(&self, agent: &AgentId) -> anyhow::Result<Vec<HeldAnswerRecord>> {
        let rows: Vec<(String, String, String, String, String, String)> = sqlx::query_as(
            "SELECT first_record, agent_id, person_id, line, run, turn \
             FROM held_answer WHERE agent_id = $1 ORDER BY asked_at, first_record",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(first_record, agent_id, person_id, line, run, turn)| HeldAnswerRecord {
                    first_record,
                    agent_id,
                    person_id,
                    line,
                    run,
                    turn,
                },
            )
            .collect())
    }

    /// **The setup's reports**, each stage's latest, verbatim, with the time it
    /// arrived, the pairing's first.
    pub async fn setup_reports(
        &self,
        setup_id: &str,
    ) -> anyhow::Result<Vec<(String, String, chrono::DateTime<chrono::Utc>)>> {
        let mut conn = self.pool.acquire().await?;
        setup_reports_on(&mut conn, setup_id).await
    }

    /// **One version of an entry's draft**, or none: what a diff reads.
    pub async fn state_draft_version(
        &self,
        entry_id: &str,
        version: i64,
    ) -> anyhow::Result<Option<Draft>> {
        let row = sqlx::query(
            "SELECT version, value, sha256, bytes, source, turn_id, person_id, saved_at \
             FROM state_draft WHERE entry_id = $1 AND version = $2",
        )
        .bind(entry_id)
        .bind(version)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(draft_of).transpose()
    }
}
