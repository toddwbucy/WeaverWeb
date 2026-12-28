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
        self.record_named_loop_install(first, agent, person_id, loop_id, sha256, bytes, None, None)
            .await
    }

    /// **An install's record naming its loop and cap** (Spec 7.12;
    /// migration `0079`), where the install named either; none names
    /// neither, read as `default` at 8.
    #[allow(clippy::too_many_arguments)]
    pub async fn record_named_loop_install(
        &self,
        first: &str,
        agent: &AgentId,
        person_id: &str,
        loop_id: &str,
        sha256: &str,
        bytes: usize,
        name: Option<&str>,
        max_decodes: Option<u64>,
    ) -> anyhow::Result<()> {
        self.record_requested_loop_install(
            first,
            agent,
            person_id,
            loop_id,
            sha256,
            bytes,
            name,
            max_decodes,
            None,
        )
        .await
    }

    /// **An install's record naming the request it was asked from** (Spec
    /// 2.17; migration `0086`), none for an install from the loops' forms.
    /// The store refuses a request that is not the agent's install request
    /// asking this version, name and cap.
    #[allow(clippy::too_many_arguments)]
    pub async fn record_requested_loop_install(
        &self,
        first: &str,
        agent: &AgentId,
        person_id: &str,
        loop_id: &str,
        sha256: &str,
        bytes: usize,
        name: Option<&str>,
        max_decodes: Option<u64>,
        request: Option<&str>,
    ) -> anyhow::Result<()> {
        let bytes = i32::try_from(bytes)?;
        let max_decodes = max_decodes.map(i32::try_from).transpose()?;
        sqlx::query(
            "INSERT INTO loop_install (first_record, agent_id, person_id, loop_id, sha256, bytes, \
             name, max_decodes, request_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person_id)
        .bind(loop_id)
        .bind(sha256)
        .bind(bytes)
        .bind(name)
        .bind(max_decodes)
        .bind(request)
        .execute(&self.pool)
        .await?;
        Ok(())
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

    /// **The name, the digest and the cap of the loop laid last** (Spec
    /// 6.6), by the installs admin answered, one whose name's removal landed
    /// after it left out: none where none landed or every one was removed.
    /// `under` asks of the one name alone.
    pub async fn loop_installed(
        &self,
        agent: &AgentId,
        under: Option<&str>,
    ) -> anyhow::Result<Option<(String, String, i32)>> {
        Ok(sqlx::query_as(
            "SELECT t.name, t.sha256, t.cap FROM ( \
               SELECT coalesce(i.name, 'default') AS name, i.sha256, \
                      coalesce(i.max_decodes, 8) AS cap, o.at, i.first_record \
               FROM loop_install i JOIN audit o ON o.answers = i.first_record \
               WHERE i.agent_id = $1 AND o.outcome = 'ok') t \
             WHERE ($2::text IS NULL OR t.name = $2) AND NOT EXISTS ( \
               SELECT 1 FROM laid_loop_removal r JOIN audit o ON o.answers = r.first_record \
               WHERE r.agent_id = $1 AND o.outcome = 'ok' AND r.name = t.name \
                 AND (o.at, r.first_record) > (t.at, t.first_record)) \
             ORDER BY t.at DESC, t.first_record DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .bind(under)
        .fetch_optional(&self.pool)
        .await?)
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
