//! **Who last wrote a draft's file, where the server knows it** (Spec
//! 2.17): a file of an agent's draft pair, by its path and the SHA-256 of the
//! bytes it holds now, matched against what the server recorded: a column
//! turn's files (`claude_turn_end.files`, migration `0052`) each name the
//! bytes they left. Where none does, the file changed outside Weaver Web.
//! The record is the server's own, never a session's word. The table
//! `draft_write` (migration `0071`) held a person's saves of a draft page that
//! left on 2027-01-02; no code writes or reads it, and its rule stays.

use chrono::{DateTime, Utc};
use sqlx::Row;

use super::{AgentId, Store};

/// **Who left the bytes a file holds**, as the server recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LastWriter {
    /// A turn of Claude Code's column: the turn's number in the agent's
    /// conversation and when it ended.
    Turn { sequence: i32, at: DateTime<Utc> },
    /// No record names these bytes, and a turn of the agent's column is
    /// running: its number and when it began (the Planner's round on #440,
    /// 2026-12-12). Its files are listed only at its end.
    Running { sequence: i32, since: DateTime<Utc> },
    /// No record of the server's names these bytes, and no turn runs.
    Outside,
}

impl Store {
    /// **Who last wrote `path` in the agent's folder, holding `sha256`**:
    /// the last column turn that left these bytes; where none did, the
    /// column's turn still running, else [`LastWriter::Outside`].
    pub async fn draft_last_writer(
        &self,
        agent: &AgentId,
        path: &str,
        sha256: &str,
    ) -> anyhow::Result<LastWriter> {
        let turn = sqlx::query(
            "SELECT t.sequence, e.ended_at FROM claude_turn_end e \
             JOIN claude_turn t ON t.turn_id = e.turn_id \
             JOIN claude_conversation c ON c.conversation_id = t.conversation_id \
             WHERE c.agent_id = $1 \
             AND e.files @> jsonb_build_array(jsonb_build_object('path', $2::text, 'sha256', $3::text)) \
             ORDER BY e.ended_at DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .bind(path)
        .bind(sha256)
        .fetch_optional(&self.pool)
        .await?
        .map(|r| LastWriter::Turn {
            sequence: r.get("sequence"),
            at: r.get("ended_at"),
        });
        if let Some(turn) = turn {
            return Ok(turn);
        }
        let running = sqlx::query(
            "SELECT t.sequence, t.started_at FROM claude_turn t \
             JOIN claude_conversation c ON c.conversation_id = t.conversation_id \
             WHERE c.agent_id = $1 \
             AND NOT EXISTS (SELECT 1 FROM claude_turn_end e WHERE e.turn_id = t.turn_id) \
             ORDER BY t.sequence DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?
        .map(|r| LastWriter::Running {
            sequence: r.get("sequence"),
            since: r.get("started_at"),
        });
        Ok(running.unwrap_or(LastWriter::Outside))
    }
}
