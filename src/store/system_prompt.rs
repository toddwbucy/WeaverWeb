//! conforms: web-the-system-prompt-is-saved-in-weaver-web
//!
//! **The system prompt's saved versions** (Spec 6.3, 7.5; migration
//! `0064`; the operator's word of 2026-12-08): the System prompt box takes
//! text on every agent, and Save keeps it in this store, versioned per
//! agent, with the person, the time and the SHA-256. A later save is a new
//! version, never an edit in place, and the table refuses an update, a
//! delete and a truncate. Install prompt sends the latest saved version.
//!
//! **A save takes a write's order** (Spec 2.13): its first record before
//! it, then, in one transaction under the identity exclusion held shared,
//! the person's session and a live grant carrying `seed` on the agent
//! re-checked, the base the text was edited from checked against the newest, a
//! text the same as the newest refused, and the row inserted with its `ok`
//! outcome committed with it. The text enters the row alone: no record, log
//! line or error carries it.

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::link::admin_service::sha256_hex;
use crate::store::access::{shared_hold, verbs_granted_in};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::commit::commit_with_outcome;
use crate::store::identity::session_stands;
use crate::store::{AgentId, Store};

/// The action every save of the system prompt is audited under.
pub const ACTION: &str = "system prompt save";

/// **The line a saver's grant carries**: the one Install prompt asks, so
/// a person who may put a prompt on the agent may write it, and an
/// observer, whose seeded role never carries `seed`, reads it alone.
pub const SAVE_LINE: &str = "seed";

/// **The shipped default**, as the repository holds it, its last line
/// break dropped: the text an agent with no saved version opens the box
/// holding, never a row until a person saves it.
const SHIPPED: &str = include_str!("../surfaces/system-prompt-default.txt");

/// The shipped default's text.
pub fn shipped_default() -> &'static str {
    SHIPPED.trim_end_matches(['\n', '\r'])
}

/// **One saved version**, as the box shows it and an install sends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub version: i64,
    pub text: String,
    pub sha256: String,
    pub bytes: i32,
    pub person_id: String,
    pub saved_at: DateTime<Utc>,
}

/// **The outcome of a save.**
#[derive(Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    /// The version written.
    Done(i64),
    /// The session or the grant carrying `seed` ended before the write.
    AuthorityGone,
    /// A version was saved since the page was read.
    Stale,
    /// The text is the same as the newest version's.
    Unchanged,
}

impl Store {
    /// **The newest saved version** of the agent's system prompt, or none.
    pub async fn system_prompt_latest(&self, agent: &AgentId) -> anyhow::Result<Option<Saved>> {
        let row = sqlx::query(
            "SELECT version, text, sha256, bytes, person_id, saved_at FROM system_prompt \
             WHERE agent_id = $1 ORDER BY version DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| Saved {
            version: row.get("version"),
            text: row.get("text"),
            sha256: row.get("sha256"),
            bytes: row.get("bytes"),
            person_id: row.get("person_id"),
            saved_at: row.get("saved_at"),
        }))
    }

    /// **The newest saved version holding the text of `sha256`, at most
    /// `head`**, or none: how the box names what the agent holds by its
    /// digest. `head` is the latest version the box read (0 where none), so
    /// a version saved after that read is never named beside an older
    /// latest (#394, round 1).
    pub async fn system_prompt_version_of(
        &self,
        agent: &AgentId,
        sha256: &str,
        head: i64,
    ) -> anyhow::Result<Option<i64>> {
        Ok(sqlx::query_scalar(
            "SELECT max(version) FROM system_prompt \
             WHERE agent_id = $1 AND sha256 = $2 AND version <= $3",
        )
        .bind(agent.as_str())
        .bind(sha256)
        .bind(head)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **The digest of the last install from here that landed**: the
    /// newest seed record (migration `0051`) whose first record's outcome
    /// is `ok`, or none. What the server knows it sent, where the agent
    /// cannot be read back.
    pub async fn system_prompt_last_installed(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<Option<String>> {
        Ok(sqlx::query_scalar(
            "SELECT p.sha256 FROM prompt_install p WHERE p.agent_id = $1 \
             AND EXISTS (SELECT 1 FROM audit a WHERE a.answers = p.first_record \
                         AND a.outcome = 'ok') \
             ORDER BY p.asked_at DESC, p.first_record DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?)
    }

    /// **A save's first record**, written before the save (Spec 2.13): the
    /// person by their session, the target the row's `sp-` identity minted
    /// for it, the action [`ACTION`]'s. Never the text.
    pub async fn system_prompt_save_first(
        &self,
        person: &str,
        draft_id: &str,
    ) -> anyhow::Result<String> {
        let principal = Principal::Person {
            person_id: person,
            method: PersonMethod::Session,
        };
        self.audit_first(principal, Target::SystemPrompt(draft_id), ACTION)
            .await
    }

    /// **A person's save of the agent's system prompt**, after its first
    /// record: in one transaction under the identity exclusion held shared,
    /// the session and a live grant carrying [`SAVE_LINE`] re-checked, the
    /// version `read` checked against the newest, a text the same as the
    /// newest refused, then the row inserted as the next version, its `ok`
    /// outcome committed with it. Two saves that read the same newest meet
    /// at the table's one row per version, and the later is stale.
    #[allow(clippy::too_many_arguments)]
    pub async fn save_system_prompt(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        draft_id: &str,
        text: &str,
        read: i64,
        first: &str,
    ) -> anyhow::Result<SaveOutcome> {
        anyhow::ensure!(
            !text.is_empty() && text.len() <= 32_768,
            "a system prompt is 1 to 32,768 bytes"
        );
        let mut tx = shared_hold(self).await?;
        let granted = if session_stands(&mut tx, session_id, person).await? {
            verbs_granted_in(&mut tx, person, agent)
                .await?
                .is_some_and(|verbs| verbs.contains(SAVE_LINE))
        } else {
            false
        };
        if !granted {
            tx.rollback().await?;
            return Ok(SaveOutcome::AuthorityGone);
        }
        let head = sqlx::query(
            "SELECT version, text FROM system_prompt WHERE agent_id = $1 \
             ORDER BY version DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        let (head, newest): (i64, Option<String>) = match head {
            Some(row) => (row.get("version"), row.get("text")),
            None => (0, None),
        };
        if head != read {
            tx.rollback().await?;
            return Ok(SaveOutcome::Stale);
        }
        if newest.as_deref() == Some(text) {
            tx.rollback().await?;
            return Ok(SaveOutcome::Unchanged);
        }
        let version = head + 1;
        let inserted = sqlx::query(
            "INSERT INTO system_prompt (draft_id, agent_id, version, text, sha256, bytes, \
             person_id, first_record) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(draft_id)
        .bind(agent.as_str())
        .bind(version)
        .bind(text)
        .bind(sha256_hex(text.as_bytes()))
        .bind(text.len() as i32)
        .bind(person)
        .bind(first)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(e)) = &inserted
            && e.constraint() == Some("system_prompt_one_row_per_version")
        {
            tx.rollback().await?;
            return Ok(SaveOutcome::Stale);
        }
        inserted?;
        commit_with_outcome(tx, ACTION, self, first).await?;
        Ok(SaveOutcome::Done(version))
    }
}
