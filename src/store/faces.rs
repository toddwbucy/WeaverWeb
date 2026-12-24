//! **The records beside the faces' asks' firsts** (Spec 7.12; migration
//! `0079`): a channel's conversation set, a loop removed and the tables
//! installed alone, each written after its ask's first record and before
//! its frame, as `held_answer` (0076) and `state_install` (0073) are; and
//! the tables' install's published save point after its answer.
//!
//! **A channel's last kept conversation** is read from these records alone
//! (the operator's ruling of 2026-12-18, Q2): the latest set of the
//! channel whose outcome record answers it `ok`. No table holds the
//! conversations themselves.

use crate::link::state_install::TablesEntry;
use crate::store::Store;
use crate::store::key::AgentId;

/// One channel's last kept conversation: the `routes` row's position, and
/// the conversation, none where the last kept set cleared it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptConversation {
    pub channel: u64,
    pub conversation: Option<String>,
}

/// **[`Store::kept_and_emptying`]'s answer**: each channel's last kept
/// conversation with its `ok` outcome's time, and the latest emptying act's
/// line and time, none where none is recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptAndEmptying {
    pub kept: Vec<(KeptConversation, chrono::DateTime<chrono::Utc>)>,
    pub emptying: Option<(String, chrono::DateTime<chrono::Utc>)>,
}

/// **The lines whose act empties every channel's setting** (the operator
/// contract's section 8.19).
pub const EMPTYING: [&str; 3] = ["install-state", "install-tables", "restore"];

impl Store {
    /// **A channel's conversation set**, beside its first: refused by the
    /// store's checks where an identity, the channel or the conversation is
    /// of another shape.
    pub async fn record_conversation_set(
        &self,
        first: &str,
        agent: &AgentId,
        person_id: &str,
        channel: u64,
        conversation: Option<&str>,
    ) -> anyhow::Result<()> {
        let channel = i64::try_from(channel)?;
        sqlx::query(
            "INSERT INTO conversation_set (first_record, agent_id, person_id, channel, \
             conversation) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person_id)
        .bind(channel)
        .bind(conversation)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **Each channel's last kept conversation**, by channel: of the sets of
    /// it whose outcome record answers them `ok`, the one whose outcome
    /// landed last, the order admin answered them in (it runs one
    /// invocation at a time), not the order they were asked, so two sets of
    /// one channel in flight at once read back the one the agent kept. A
    /// channel never kept is absent.
    pub async fn kept_conversations(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<Vec<KeptConversation>> {
        let rows: Vec<(i64, Option<String>)> = sqlx::query_as(
            "SELECT DISTINCT ON (c.channel) c.channel, c.conversation \
             FROM conversation_set c \
             JOIN audit o ON o.answers = c.first_record AND o.outcome = 'ok' \
             WHERE c.agent_id = $1 \
             ORDER BY c.channel, o.at DESC, o.audit_id DESC",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(channel, conversation)| {
                Ok(KeptConversation {
                    channel: u64::try_from(channel)?,
                    conversation,
                })
            })
            .collect()
    }

    /// **Each channel's last kept conversation with when it was kept, and
    /// the latest act that emptied the channels' settings, at one snapshot**
    /// (CodeRabbit on #484). The kept: [`Store::kept_conversations`], each
    /// with its `ok` outcome's time. The emptying (the operator contract's
    /// section 8.19: `install-state`, `install-tables` and `restore` each
    /// empty them): a person's ask of the line whose outcome record answers
    /// it `ok`, by its line and that outcome's time. Read at `REPEATABLE
    /// READ`, since each statement of a `READ COMMITTED` transaction takes a
    /// snapshot of its own: an emptying and a later keep landing between the
    /// two reads would show the emptying without the keep, and set-again
    /// would set the older conversation again.
    pub async fn kept_and_emptying(&self, agent: &AgentId) -> anyhow::Result<KeptAndEmptying> {
        self.kept_and_emptying_held(agent, None).await
    }

    /// [`Store::kept_and_emptying`], held between its two reads where a
    /// test passes `hold`: it says the first is read, then waits for the go.
    pub(crate) async fn kept_and_emptying_held(
        &self,
        agent: &AgentId,
        hold: Option<(
            tokio::sync::oneshot::Sender<()>,
            tokio::sync::oneshot::Receiver<()>,
        )>,
    ) -> anyhow::Result<KeptAndEmptying> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let rows: Vec<(i64, Option<String>, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "SELECT DISTINCT ON (c.channel) c.channel, c.conversation, o.at \
             FROM conversation_set c \
             JOIN audit o ON o.answers = c.first_record AND o.outcome = 'ok' \
             WHERE c.agent_id = $1 \
             ORDER BY c.channel, o.at DESC, o.audit_id DESC",
        )
        .bind(agent.as_str())
        .fetch_all(&mut *tx)
        .await?;
        if let Some((reached, go)) = hold {
            let _ = reached.send(());
            let _ = go.await;
        }
        let emptying = sqlx::query_as(
            "SELECT f.action, o.at FROM audit o JOIN audit f ON o.answers = f.audit_id \
             WHERE f.target_id = $1 AND f.action = ANY($2) AND o.outcome = 'ok' \
             ORDER BY o.at DESC, o.audit_id DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .bind(&EMPTYING[..])
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        let kept = rows
            .into_iter()
            .map(|(channel, conversation, at)| {
                Ok((
                    KeptConversation {
                        channel: u64::try_from(channel)?,
                        conversation,
                    },
                    at,
                ))
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(KeptAndEmptying { kept, emptying })
    }

    /// **A loop's removal**, beside its first: refused by the store's
    /// checks where an identity or the name is of another shape.
    pub async fn record_loop_removal(
        &self,
        first: &str,
        agent: &AgentId,
        person_id: &str,
        name: &str,
        request: Option<&str>,
    ) -> anyhow::Result<()> {
        sqlx::query(
            "INSERT INTO laid_loop_removal (first_record, agent_id, person_id, name, request_id) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person_id)
        .bind(name)
        .bind(request)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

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

    /// **The tables' install**, beside its first: the version laid, each
    /// table sent in its order, and each row sent by its place, in one
    /// transaction.
    pub async fn tables_install_record(
        &self,
        first: &str,
        agent: &AgentId,
        person: &str,
        laid: &str,
        entries: &[TablesEntry],
    ) -> anyhow::Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO tables_install (first_record, agent_id, person_id, laid_version_id, \
             tables) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person)
        .bind(laid)
        .bind(i32::try_from(entries.len())?)
        .execute(&mut *tx)
        .await?;
        for (ordinal, e) in entries.iter().enumerate() {
            sqlx::query(
                "INSERT INTO tables_install_entry (first_record, ordinal, table_name, \
                 table_rows, sha256, bytes) VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(first)
            .bind(i32::try_from(ordinal)?)
            .bind(&e.table)
            .bind(e.table_rows)
            .bind(&e.sha256)
            .bind(e.bytes)
            .execute(&mut *tx)
            .await?;
        }
        let (mut tables, mut places, mut ids, mut versions) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for e in entries {
            for (place, (row_id, version)) in e.rows.iter().enumerate() {
                tables.push(e.table.as_str());
                places.push(i32::try_from(place)?);
                ids.push(row_id.as_str());
                versions.push(*version);
            }
        }
        if !ids.is_empty() {
            sqlx::query(
                "INSERT INTO tables_install_row (first_record, table_name, place, row_id, \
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
}
