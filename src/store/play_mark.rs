//! **The marks of talks that are played on** (Spec 7.13, migration `0101`): a
//! row for each, written before the agent is asked, so that a mark whose
//! answer was lost is still lifted.

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::store::{AgentId, Store};

/// One mark that the agent has not let go of yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkRow {
    pub mark_id: String,
    pub agent_id: AgentId,
    pub save_point: String,
    pub began_at: DateTime<Utc>,
    /// When its replay was taken.
    pub stands: Option<DateTime<Utc>>,
    /// It ended or did not begin.
    pub over: bool,
}

impl Store {
    /// The row of a mark to be asked for. **The agent's marks before it are
    /// over**: a talk is played on only where none stands.
    pub async fn begin_play_mark(
        &self,
        mark_id: &str,
        agent: &AgentId,
        person_id: &str,
        save_point: &str,
    ) -> anyhow::Result<()> {
        sqlx::query(
            "WITH before AS (UPDATE trace.play_on_mark SET over_at = $5 \
             WHERE agent_id = $2 AND over_at IS NULL) \
             INSERT INTO trace.play_on_mark (mark_id, agent_id, person_id, save_point, began_at) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(mark_id)
        .bind(agent.as_str())
        .bind(person_id)
        .bind(save_point)
        // By this server's own clock, which a look holds it against.
        .bind(Utc::now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Every mark that is not off yet, the oldest first.
    pub async fn play_marks(&self) -> anyhow::Result<Vec<MarkRow>> {
        let rows = sqlx::query(
            "SELECT mark_id, agent_id, save_point, began_at, stands_at AS stands, \
             over_at IS NOT NULL AS over FROM trace.play_on_mark WHERE off_at IS NULL \
             ORDER BY began_at",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(MarkRow {
                    mark_id: row.get("mark_id"),
                    agent_id: row
                        .get::<String, _>("agent_id")
                        .parse()
                        .map_err(|e: String| anyhow::anyhow!(e))?,
                    save_point: row.get("save_point"),
                    began_at: row.get("began_at"),
                    stands: row.get("stands"),
                    over: row.get("over"),
                })
            })
            .collect()
    }

    /// Its replay was taken by the agent.
    pub async fn play_mark_stands(&self, mark_id: &str) -> anyhow::Result<()> {
        self.play_mark_at(mark_id, "stands_at").await
    }

    /// It ended or did not begin.
    pub async fn play_mark_over(&self, mark_id: &str) -> anyhow::Result<()> {
        self.play_mark_at(mark_id, "over_at").await
    }

    /// The agent let go of it.
    pub async fn play_mark_off(&self, mark_id: &str) -> anyhow::Result<()> {
        self.play_mark_at(mark_id, "off_at").await
    }

    async fn play_mark_at(&self, mark_id: &str, column: &'static str) -> anyhow::Result<()> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE trace.play_on_mark SET {column} = COALESCE({column}, $2) WHERE mark_id = $1"
        )))
        .bind(mark_id)
        .bind(Utc::now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
