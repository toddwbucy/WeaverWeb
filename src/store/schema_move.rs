//! conforms: web-the-move-is-asked-from-the-schemas-page
//!
//! **The move's records** (Spec 6.4, 7.9; migration `0073`): a lay's and an
//! install's rows, each written after its ask's first record and before its
//! frame, and each answer's beside it. **The latest lay answered
//! `schema_laid` names the version laid on the agent**, the one Install
//! state judges the rows against. Never a file's text or a value: the
//! version holds the file, and each entry stands in its own rows.

use sqlx::Row;

use crate::link::state_install::InstallEntry;
use crate::state_value::ENTRIES_MOST;
use crate::store::{AgentId, Store};

/// **The version laid on an agent**, as its latest answered lay names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Laid {
    pub version_id: String,
    pub sha256: String,
    pub first_record: String,
}

impl Store {
    /// **A lay's record** (Spec 7.9): the version sent, its number as the
    /// frame names it, and the file's digest and length.
    #[allow(clippy::too_many_arguments)]
    pub async fn schema_lay_record(
        &self,
        first: &str,
        agent: &AgentId,
        person: &str,
        version_id: &str,
        version: u64,
        sha256: &str,
        bytes: usize,
    ) -> anyhow::Result<()> {
        let version = i64::try_from(version)?;
        let bytes = i32::try_from(bytes)?;
        sqlx::query(
            "INSERT INTO schema_lay (first_record, agent_id, person_id, version_id, version, \
             origin, sha256, bytes) VALUES ($1, $2, $3, $4, $5, $4, $6, $7)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person)
        .bind(version_id)
        .bind(version)
        .bind(sha256)
        .bind(bytes)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **A lay's answer at exit 0**, `schema_laid`, kept beside its record.
    pub async fn schema_lay_answered(&self, first: &str, again: bool) -> anyhow::Result<()> {
        sqlx::query("INSERT INTO schema_lay_answer (first_record, again) VALUES ($1, $2)")
            .bind(first)
            .bind(again)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// **The version laid on the agent**, or none where no lay of its was
    /// answered `schema_laid`.
    pub async fn schema_laid(&self, agent: &AgentId) -> anyhow::Result<Option<Laid>> {
        let row = sqlx::query(
            "SELECT l.version_id, l.sha256, l.first_record FROM schema_lay l \
             JOIN schema_lay_answer a USING (first_record) \
             WHERE l.agent_id = $1 ORDER BY a.answered_at DESC, l.asked_at DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Laid {
            version_id: r.get("version_id"),
            sha256: r.get("sha256"),
            first_record: r.get("first_record"),
        }))
    }

    /// **Whether an `unload` or a `force-unload` of the agent ended well
    /// after `since`** (Spec 6.6), by its record, whoever asked it here.
    pub async fn unloaded_since(
        &self,
        agent: &AgentId,
        since: chrono::DateTime<chrono::Utc>,
    ) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM audit o JOIN audit f ON o.answers = f.audit_id \
             WHERE f.target_id = $1 AND f.action IN ('unload', 'force-unload') \
             AND o.outcome = 'ok' AND o.at > $2)",
        )
        .bind(agent.as_str())
        .bind(since)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **Whether the agent's state stands installed** (Spec 6.6): an install
    /// judged against the version `laid` was answered `ok`, or the agent has
    /// loaded once, which one with no route refuses.
    pub async fn state_stands(&self, agent: &AgentId, laid: &str) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM state_install i JOIN audit a \
             ON a.answers = i.first_record AND a.outcome = 'ok' \
             WHERE i.agent_id = $1 AND i.laid_version_id = $2) \
             OR EXISTS (SELECT 1 FROM agent WHERE agent_id = $1 \
             AND first_loaded_at IS NOT NULL)",
        )
        .bind(agent.as_str())
        .bind(laid)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **An install's record** (Spec 7.9): the version laid the rows were
    /// judged against, the prompt's saved version, digest and length, and
    /// each entry sent, in the order sent. Never the prompt or a value.
    pub async fn state_install_record(
        &self,
        first: &str,
        agent: &AgentId,
        person: &str,
        laid: &str,
        prompt: (i64, &str, i32),
        entries: &[InstallEntry],
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            entries.len() <= ENTRIES_MOST,
            "an install sends at most {ENTRIES_MOST} entries"
        );
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO state_install (first_record, agent_id, person_id, laid_version_id, \
             prompt_version, prompt_sha256, prompt_bytes, entries) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person)
        .bind(laid)
        .bind(prompt.0)
        .bind(prompt.1)
        .bind(prompt.2)
        .bind(entries.len() as i32)
        .execute(&mut *tx)
        .await?;
        for (ordinal, e) in entries.iter().enumerate() {
            let (entry_id, entry_version, draft_version) = match &e.entry {
                Some((id, ev, dv)) => (Some(id.as_str()), Some(*ev), Some(*dv)),
                None => (None, None, None),
            };
            sqlx::query(
                "INSERT INTO state_install_entry (first_record, ordinal, key, entry_id, \
                 entry_version, draft_version, table_rows, sha256, bytes) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(first)
            .bind(ordinal as i32)
            .bind(&e.key)
            .bind(entry_id)
            .bind(entry_version)
            .bind(draft_version)
            .bind(e.table_rows)
            .bind(&e.sha256)
            .bind(e.bytes)
            .execute(&mut *tx)
            .await?;
        }
        // Each row every table sent, by its place (migration 0078), in one
        // statement whatever the count of rows.
        let sent = entries.iter().flat_map(|e| {
            e.rows
                .iter()
                .enumerate()
                .map(move |(place, row)| (e, place, row))
        });
        let (mut tables, mut places, mut ids, mut versions) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (e, place, (row_id, version)) in sent {
            tables.push(e.key.as_str());
            places.push(i32::try_from(place)?);
            ids.push(row_id.as_str());
            versions.push(*version);
        }
        if !ids.is_empty() {
            sqlx::query(
                "INSERT INTO state_install_row (first_record, table_name, place, row_id, \
                 row_version) SELECT $1, t, p, r, v \
                 FROM unnest($2::text[], $3::int[], $4::text[], $5::bigint[]) AS u(t, p, r, v)",
            )
            .bind(first)
            .bind(&tables)
            .bind(&places)
            .bind(&ids)
            .bind(&versions)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
