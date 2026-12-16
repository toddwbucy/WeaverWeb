//! **The record beside a held turn's answer's first** (the operator
//! contract's section 8.17; migration `0076`): the line a person asked,
//! `release-turn` or `refuse-turn`, and the run and turn of the held turn
//! it answered, written after the ask's first record and before its frame.
//! The first record's action is the line and its outcome the answer's;
//! this row names which held turn the answer was for.

use crate::store::Store;
use crate::store::key::AgentId;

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
    /// **An answer's record**, beside its first: refused by the store's
    /// checks where an identity, the line, the run or the turn is of
    /// another shape.
    pub async fn record_held_answer(
        &self,
        first: &str,
        agent: &AgentId,
        person_id: &str,
        line: &str,
        run: &str,
        turn: &str,
    ) -> anyhow::Result<()> {
        sqlx::query(
            "INSERT INTO held_answer (first_record, agent_id, person_id, line, run, turn) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person_id)
        .bind(line)
        .bind(run)
        .bind(turn)
        .execute(&self.pool)
        .await?;
        Ok(())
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
}
