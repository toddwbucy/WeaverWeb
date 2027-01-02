//! **Claude Code's asks and runs at the store** (Spec 2.16, migration
//! `0040`). An ask's first record is the audit's (`store::audit`); its
//! row here holds what the audit's columns do not, written in the identity
//! transaction that re-checks the admin's grant before the service is
//! dialed; its `ok` outcome commits with a `send`'s run. **No row holds the
//! credential's value**: a `credential_set` keeps its kind and its size.

use crate::store::access::verbs_granted_in;
use crate::store::admin::{Refusal, authorized};
use crate::store::claude_conversation::TurnRow;
use crate::store::commit::commit_with_outcome;
use crate::store::{AgentId, Store};

/// **An ask's row**, beside its word: what it carried, measured, and for a
/// `send` its message whole.
#[derive(Debug, Clone, Default)]
pub struct AskRow {
    pub ask: &'static str,
    pub message: Option<String>,
    pub context_items: Option<i32>,
    pub context_bytes: Option<i32>,
    pub run_id: Option<String>,
    pub path: Option<String>,
    pub draft: Option<String>,
    pub credential_kind: Option<&'static str>,
    pub value_bytes: Option<i32>,
    pub line_bytes: i32,
    /// The agent the ask is of, where it is of one.
    pub agent_id: Option<String>,
}

/// **A fresh ask's identity**, `ca-` and sixteen hex digits from the
/// operating system's random source.
pub fn draw_ask_id() -> String {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).expect("the operating system's random source answers");
    format!("ca-{}", crate::store::identity::hex(&bytes))
}

/// Whether `run` is a run's identity: `cr-` and sixteen lowercase hex.
pub fn is_run_id(run: &str) -> bool {
    run.len() == 19
        && run.starts_with("cr-")
        && run[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl Store {
    /// **The ask's row, in the identity transaction that re-checks the
    /// admin's grant, and their grant on `agent` where the ask is of one**
    /// (Spec 2.13, 2.16), after its first record and before
    /// the service is dialed: a session closed or a grant gone since the
    /// gate refuses it, nothing written. Its COMMIT is the step's last
    /// statement under the write's bound (`deadline::commit_sent`): the
    /// service's wait that follows is the ask's own.
    pub async fn claude_ask_row(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        ask_id: &str,
        row: &AskRow,
        agent: Option<&AgentId>,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        if let Some(agent) = agent
            && verbs_granted_in(&mut tx, admin, agent).await?.is_none()
        {
            return Ok(Err(Refusal::NoSuchAgent));
        }
        sqlx::query(
            "INSERT INTO claude_ask (ask_id, first_record, person_id, ask, message, \
             context_items, context_bytes, run_id, path, draft, credential_kind, value_bytes, \
             line_bytes, agent_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, \
             (SELECT a.agent_id FROM agent a WHERE a.agent_id::text = $14))",
        )
        .bind(ask_id)
        .bind(first)
        .bind(admin)
        .bind(row.ask)
        .bind(&row.message)
        .bind(row.context_items)
        .bind(row.context_bytes)
        .bind(&row.run_id)
        .bind(&row.path)
        .bind(&row.draft)
        .bind(row.credential_kind)
        .bind(row.value_bytes)
        .bind(row.line_bytes)
        .bind(&row.agent_id)
        .execute(&mut *tx)
        .await?;
        crate::deadline::commit_sent();
        tx.commit().await?;
        Ok(Ok(()))
    }

    /// **The agent whose turn `run` is**, none where it is no agent's: a
    /// send from the panel, or a run this server never kept.
    pub async fn claude_agent_of_run(&self, run: &str) -> anyhow::Result<Option<AgentId>> {
        let agent: Option<String> = sqlx::query_scalar(
            "SELECT c.agent_id::text FROM claude_turn t \
             JOIN claude_conversation c USING (conversation_id) WHERE t.run_id = $1",
        )
        .bind(run)
        .fetch_optional(&self.pool)
        .await?;
        agent
            .map(|agent| agent.parse().map_err(|e: String| anyhow::anyhow!(e)))
            .transpose()
    }

    /// **The ask's `ok` outcome**, and with it the run a `send` was
    /// answered with, and where the send was a turn of an agent's
    /// conversation, the turn and its follow's first record
    /// (`store::claude_conversation`), in one transaction
    /// (`store::commit`). Answers the follow's first record.
    pub async fn claude_ask_answered(
        &self,
        first: &str,
        ask_id: &str,
        admin: &str,
        run: Option<&str>,
        turn: Option<&TurnRow>,
    ) -> anyhow::Result<Option<String>> {
        let mut tx = self.begin().await?;
        let mut follow = None;
        if let Some(run) = run {
            sqlx::query("INSERT INTO claude_run (run_id, ask_id, person_id) VALUES ($1, $2, $3)")
                .bind(run)
                .bind(ask_id)
                .bind(admin)
                .execute(&mut *tx)
                .await?;
            if let Some(turn) = turn {
                follow = Some(Store::claude_turn_in(&mut tx, turn, ask_id, run, admin).await?);
            }
        }
        commit_with_outcome(tx, "claude-code ask", self, first).await?;
        Ok(follow)
    }
}
