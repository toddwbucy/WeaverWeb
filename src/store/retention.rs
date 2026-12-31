//! **"Pack traces older than"** (Spec 7.13, migration `0095`): a person's
//! time for one agent, and what the catalog says of the agent's runs for the
//! choice of the next pack ([`crate::retention`]).

use chrono::{DateTime, Utc};
use sqlx::Row;

use super::catch::{FINISHED, FOLLOWS, run_of};
use super::trace_setting::Changed;
use super::{AgentId, Store};
use crate::retention::Run;

/// One agent's row. No row is no time, and version 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retention {
    /// None where a person set it back to off.
    pub days: Option<u32>,
    pub version: i64,
    /// The current name of the person who set it.
    pub by: String,
    pub at: DateTime<Utc>,
}

impl Store {
    pub async fn retention(&self, agent: &AgentId) -> anyhow::Result<Option<Retention>> {
        let row = sqlx::query(
            "SELECT t.days, t.version, p.name, t.set_at FROM trace.retention t \
             JOIN person p ON p.person_id = t.set_by WHERE t.agent_id = $1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| Retention {
            days: row.get::<Option<i32>, _>("days").map(|days| days as u32),
            version: row.get("version"),
            by: row.get("name"),
            at: row.get("set_at"),
        }))
    }

    /// **Every run of the agent as the choice reads it**, by its feed's place
    /// and its line; the length of its file is the caller's to find.
    pub async fn runs_to_pack(&self, agent: &AgentId) -> anyhow::Result<Vec<Run>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT r.*, f.place, {FINISHED} AS finished, coalesce(s.made, '{{}}') AS made, \
             EXISTS (SELECT 1 FROM trace.break b WHERE b.feed_id = r.feed_id \
             AND b.n BETWEEN r.run_n AND r.last_n AND b.kind IN ('lost', 'chain', 'twice')) AS broken, \
             {FOLLOWS} AS each_follows \
             FROM trace.run r JOIN trace.feed f USING (feed_id) \
             LEFT JOIN (SELECT made_feed, made_run, array_agg(digest) AS made \
             FROM trace.save_point WHERE agent_id = $1 GROUP BY made_feed, made_run) s \
             ON s.made_feed = r.feed_id AND s.made_run = r.run_n \
             WHERE f.agent_id = $1 ORDER BY f.place, r.run_n"
        )))
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        let run = |row: &sqlx::postgres::PgRow| Run {
            row: run_of(row),
            place: row.get("place"),
            finished: row.get("finished"),
            read: row.get("facts_read"),
            made: row.get("made"),
            broken: row.get("broken"),
            follows: row.get("each_follows"),
            held: None,
        };
        Ok(rows.iter().map(run).collect())
    }
}

/// **A person's change of the time** (Spec 7.13, 2.13), its first record
/// `first` written already: the session and the `operator` grant checked again
/// under the identity exclusion held shared, then the row moved from the
/// version that the page read, and the outcome committed with it.
pub async fn change(
    store: &Store,
    session_id: i64,
    person: &str,
    agent: &AgentId,
    days: Option<u32>,
    version: i64,
    first: &str,
) -> anyhow::Result<Changed> {
    let mut tx = super::access::shared_hold(store).await?;
    if !super::identity::operates(&mut tx, session_id, person, agent).await? {
        tx.rollback().await?;
        return Ok(Changed::AuthorityGone);
    }
    // A person who read no row, version 0, makes it, where nobody else did
    // since. Any other moves the row of the version that they read.
    let sql = if version == 0 {
        "INSERT INTO trace.retention (agent_id, days, version, set_by, set_record) \
         VALUES ($1, $2, $5 + 1, $3, $4) ON CONFLICT (agent_id) DO NOTHING"
    } else {
        "UPDATE trace.retention SET days = $2, version = version + 1, set_by = $3, \
         set_at = clock_timestamp(), set_record = $4 WHERE agent_id = $1 AND version = $5"
    };
    let moved = sqlx::query(sql)
        .bind(agent.as_str())
        .bind(days.map(|days| days as i32))
        .bind(person)
        .bind(first)
        .bind(version)
        .execute(&mut *tx)
        .await?;
    if moved.rows_affected() != 1 {
        tx.rollback().await?;
        return Ok(Changed::Stale);
    }
    super::commit::commit_with_outcome(tx, "trace retention change", store, first).await?;
    Ok(Changed::Done)
}
