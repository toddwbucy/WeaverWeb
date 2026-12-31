//! **The marks ahead of a pack** (Spec 7.13, migration `0100`): the save point
//! that an agent's next pack is to end at. The row stands before the agent is
//! asked, so a mark whose answer was lost is still found and lifted.

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::store::{AgentId, Store};

/// One mark ahead, whatever became of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AheadRow {
    /// The number that its pack is to bear.
    pub pack_id: String,
    pub agent_id: AgentId,
    pub seal: String,
    pub began_at: DateTime<Utc>,
    /// Since when the agent says that the mark stands.
    pub stands: Option<DateTime<Utc>>,
    /// No pack comes of it.
    pub over: bool,
    /// What the agent said, where it did not put the mark, and when.
    pub refused: Option<(String, DateTime<Utc>)>,
    /// The agent let go of it.
    pub off: bool,
}

impl AheadRow {
    /// It waits for its pack.
    pub fn waits(&self) -> bool {
        !self.over
    }

    /// No pack comes of it, and the agent may hold it still.
    pub fn goes(&self) -> bool {
        self.over && !self.off
    }
}

fn row_of(row: &sqlx::postgres::PgRow) -> anyhow::Result<AheadRow> {
    let agent: String = row.get("agent_id");
    Ok(AheadRow {
        pack_id: row.get("pack_id"),
        agent_id: agent.parse().map_err(|e: String| anyhow::anyhow!(e))?,
        seal: row.get("seal"),
        began_at: row.get("began_at"),
        stands: row.get("stands_at"),
        over: row.get("over"),
        refused: row
            .get::<Option<String>, _>("refused")
            .zip(row.get("refused_at")),
        off: row.get("off"),
    })
}

impl Store {
    /// **The agents that the choice of a pack looks at**: those with a time, and
    /// those whose mark ahead waits or is to go.
    pub async fn agents_to_pack(&self) -> anyhow::Result<Vec<AgentId>> {
        let rows: Vec<String> = sqlx::query_scalar(
            "SELECT agent_id::TEXT FROM trace.retention WHERE days IS NOT NULL \
             UNION SELECT agent_id::TEXT FROM trace.mark_ahead \
             WHERE used_at IS NULL AND off_at IS NULL ORDER BY 1",
        )
        .fetch_all(&self.pool)
        .await?;
        let agent = |id: String| id.parse().map_err(|e: String| anyhow::anyhow!(e));
        rows.into_iter().map(agent).collect()
    }

    /// **The agent's marks ahead that are no pack's yet**: those that are to go,
    /// and the latest whatever became of it. The one that waits is the first,
    /// and then the latest.
    pub async fn marks_ahead(&self, agent: &AgentId) -> anyhow::Result<Vec<AheadRow>> {
        let rows = sqlx::query(
            "SELECT * FROM (SELECT pack_id, agent_id, seal, began_at, refused, refused_at, \
             used_at, off_at, stands_at, over_at IS NOT NULL AS over, \
             off_at IS NOT NULL AS off, row_number() OVER \
             (ORDER BY used_at IS NULL AND over_at IS NULL DESC, began_at DESC) AS place \
             FROM trace.mark_ahead WHERE agent_id = $1) m \
             WHERE used_at IS NULL AND (place = 1 OR off_at IS NULL) ORDER BY place",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(row_of).collect()
    }

    /// The row of a mark that is about to be asked for.
    pub async fn begin_mark_ahead(
        &self,
        pack_id: &str,
        agent: &AgentId,
        seal: &str,
        now: DateTime<Utc>,
    ) -> anyhow::Result<()> {
        sqlx::query(
            "INSERT INTO trace.mark_ahead (pack_id, agent_id, seal, began_at) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(pack_id)
        .bind(agent.as_str())
        .bind(seal)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The agent said that it stands.
    pub async fn mark_ahead_stands(&self, pack_id: &str) -> anyhow::Result<()> {
        self.mark_ahead_set(
            pack_id,
            "stands_at = coalesce(stands_at, clock_timestamp())",
        )
        .await
    }

    /// No pack comes of it.
    pub async fn mark_ahead_over(&self, pack_id: &str) -> anyhow::Result<()> {
        self.mark_ahead_set(pack_id, "over_at = coalesce(over_at, clock_timestamp())")
            .await
    }

    /// The agent let go of it.
    pub async fn mark_ahead_off(&self, pack_id: &str) -> anyhow::Result<()> {
        self.mark_ahead_set(pack_id, "off_at = coalesce(off_at, clock_timestamp())")
            .await
    }

    async fn mark_ahead_set(&self, pack_id: &str, set: &'static str) -> anyhow::Result<()> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE trace.mark_ahead SET {set} WHERE pack_id = $1 AND used_at IS NULL"
        )))
        .bind(pack_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **The agent did not put it**, and why. It is asked to let go of it all
    /// the same, since an earlier ask may have put it and lost its answer.
    pub async fn mark_ahead_refused(
        &self,
        pack_id: &str,
        why: &str,
        now: DateTime<Utc>,
    ) -> anyhow::Result<()> {
        sqlx::query(
            "UPDATE trace.mark_ahead SET refused = $2, refused_at = $3, \
             over_at = clock_timestamp() WHERE pack_id = $1 AND used_at IS NULL AND over_at IS NULL",
        )
        .bind(pack_id)
        .bind(why)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **The audit's record of the change of the days that stands**, where that
    /// one set `days`.
    pub(crate) async fn retention_record(
        &self,
        agent: &AgentId,
        days: u32,
    ) -> anyhow::Result<Option<String>> {
        let record = "SELECT set_record::TEXT FROM trace.retention \
                      WHERE agent_id = $1 AND days = $2";
        let record = sqlx::query_scalar(record).bind(agent.as_str());
        let record = record.bind(i64::from(days));
        Ok(record.fetch_optional(&self.pool).await?)
    }
}
