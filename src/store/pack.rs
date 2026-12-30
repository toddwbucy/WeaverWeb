//! conforms: web-a-packed-run-is-read-from-its-pack
//!
//! **The packs of old traces, in the catalog** (Spec 7.13, migration `0092`).
//! A pack is begun with its runs, and is then either sealed in one
//! transaction with every run's row, or not made, with the reason. Until that
//! transaction every reader reads a run's loose file, and after it the pack.

use anyhow::Context;
use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::store::catch::{BreakRow, FINISHED, RunRow};
use crate::store::{AgentId, Store};

/// A new pack's serial number: `tp-` and 16 hex digits.
pub fn draw_pack_id() -> String {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).expect("the operating system's random source answers");
    format!("tp-{}", super::identity::hex(&bytes))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackState {
    Making,
    NotMade,
    Sealed,
    /// Sealed, and its file is not there or is another.
    Missing,
}

/// One pack's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackRow {
    pub pack_id: String,
    pub agent_id: String,
    /// What a person reads: "pack 3 of this agent".
    pub count: u32,
    pub state: PackState,
    pub seal: String,
    pub before: Option<String>,
    /// The audit's first record of its making.
    pub record: String,
    pub began_at: DateTime<Utc>,
    pub why: Option<String>,
    /// The file's length and SHA-256, once it is sealed.
    pub file: Option<(u64, String)>,
    pub sealed_at: Option<DateTime<Utc>>,
    pub missing_since: Option<DateTime<Utc>>,
    pub loose_gone_at: Option<DateTime<Utc>>,
}

/// A run by its feed and the number of its `run` line.
pub type RunKey = (String, u64);

/// What a pack is begun with.
pub struct NewPack<'a> {
    pub pack_id: &'a str,
    pub agent: &'a AgentId,
    pub seal: &'a str,
    pub before: Option<&'a str>,
    pub runs: &'a [RunKey],
    /// The audit's first record, written already.
    pub record: &'a str,
}

/// **Why no pack was begun**: nothing is written then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotBegun {
    /// Another pack of this agent is being made.
    Another,
    /// The run is dropped, packed, not finished, not read yet, none of this
    /// agent's, or a line of it is `lost`, breaks its chain or came `twice`.
    Run(RunKey),
}

/// One run as its pack holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedAs {
    pub feed_id: String,
    pub run_n: u64,
    pub length: u64,
    /// Of the whole file.
    pub sha256: String,
    /// Of its last line, as the next line's `prev` names it.
    pub last_hash: String,
}

/// **What the manifest says of a pack that is being made** (Spec 7.13), read
/// from the catalog alone, so a start that goes on with it says the same.
#[derive(Debug, Clone)]
pub struct ToPack {
    pub row: PackRow,
    /// The seal's file name and the position it covers.
    pub seal_name: Option<String>,
    pub covers: (Option<String>, Option<u64>),
    /// The seal of the pack before it.
    pub before_seal: Option<String>,
    /// By their feed's place and their line.
    pub runs: Vec<PackRun>,
    /// The feeds of those runs: identity, instance and place.
    pub feeds: Vec<(String, String, u64)>,
    /// Dropped runs that stood among them.
    pub dropped: Vec<RunRow>,
}

/// One run that a pack is to hold.
#[derive(Debug, Clone)]
pub struct PackRun {
    pub run: RunRow,
    /// The save points that it made, by their lines.
    pub save_points: Vec<String>,
    /// The reason that a later load's `reset` gives for its end.
    pub reset: Option<String>,
    pub breaks: Vec<BreakRow>,
    /// The hash of its last line, as the line after it names it, where that
    /// line is held.
    pub after: Option<String>,
}

const COLUMNS: &str = "pack_id, agent_id, count, state, seal, before_pack, record, began_at, why, \
     bytes, sha256, sealed_at, missing_since, loose_gone_at";

fn pack_of(row: &sqlx::postgres::PgRow) -> PackRow {
    PackRow {
        pack_id: row.get("pack_id"),
        agent_id: row.get("agent_id"),
        count: row.get::<i32, _>("count") as u32,
        state: match row.get::<String, _>("state").as_str() {
            "making" => PackState::Making,
            "sealed" => PackState::Sealed,
            "missing" => PackState::Missing,
            _ => PackState::NotMade,
        },
        seal: row.get("seal"),
        before: row.get("before_pack"),
        record: row.get("record"),
        began_at: row.get("began_at"),
        why: row.get("why"),
        file: row
            .get::<Option<i64>, _>("bytes")
            .map(|n| n as u64)
            .zip(row.get("sha256")),
        sealed_at: row.get("sealed_at"),
        missing_since: row.get("missing_since"),
        loose_gone_at: row.get("loose_gone_at"),
    }
}

impl Store {
    /// The agent's packs, by their count, those not made among them.
    pub async fn packs(&self, agent: &AgentId) -> anyhow::Result<Vec<PackRow>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM trace.pack WHERE agent_id = $1 ORDER BY count, began_at"
        )))
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(pack_of).collect())
    }

    pub async fn pack(&self, pack_id: &str) -> anyhow::Result<Option<PackRow>> {
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM trace.pack WHERE pack_id = $1"
        )))
        .bind(pack_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.as_ref().map(pack_of))
    }

    /// **Step 1 of a pack** (Spec 7.13): its row "being made" with its runs,
    /// and the count a person reads. Each run's row is locked, so a drop of
    /// it either came first and is seen here, or finds the pack.
    pub async fn begin_pack(&self, new: &NewPack<'_>) -> anyhow::Result<Result<u32, NotBegun>> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT 1 FROM agent WHERE agent_id = $1 FOR UPDATE")
            .bind(new.agent.as_str())
            .execute(&mut *tx)
            .await?;
        let another: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM trace.pack WHERE agent_id = $1 AND state = 'making')",
        )
        .bind(new.agent.as_str())
        .fetch_one(&mut *tx)
        .await?;
        if another {
            return Ok(Err(NotBegun::Another));
        }
        anyhow::ensure!(!new.runs.is_empty(), "a pack holds a run at least");
        let count: i32 = sqlx::query_scalar(
            "INSERT INTO trace.pack (pack_id, agent_id, count, state, seal, before_pack, record) \
             SELECT $1, $2, coalesce(max(count), 0) + 1, 'making', $3, $4, $5 FROM trace.pack \
             WHERE agent_id = $2 AND state <> 'not_made' RETURNING count",
        )
        .bind(new.pack_id)
        .bind(new.agent.as_str())
        .bind(new.seal)
        .bind(new.before)
        .bind(new.record)
        .fetch_one(&mut *tx)
        .await?;
        for run in new.runs {
            let fits: Option<bool> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT r.dropped_at IS NULL AND r.pack_id IS NULL AND r.facts_read \
                 AND {FINISHED} AND NOT EXISTS (SELECT 1 FROM trace.break b \
                 WHERE b.feed_id = r.feed_id AND b.n BETWEEN r.run_n AND r.last_n \
                 AND b.kind IN ('lost', 'chain', 'twice')) \
                 FROM trace.run r JOIN trace.feed f USING (feed_id) \
                 WHERE r.feed_id = $1 AND r.run_n = $2 AND f.agent_id = $3 FOR UPDATE OF r"
            )))
            .bind(&run.0)
            .bind(run.1 as i64)
            .bind(new.agent.as_str())
            .fetch_optional(&mut *tx)
            .await?;
            if fits != Some(true) {
                return Ok(Err(NotBegun::Run(run.clone())));
            }
            sqlx::query("INSERT INTO trace.pack_run (pack_id, feed_id, run_n) VALUES ($1, $2, $3)")
                .bind(new.pack_id)
                .bind(&run.0)
                .bind(run.1 as i64)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(Ok(count as u32))
    }

    /// What the pack is to hold, where it is being made.
    pub async fn to_pack(&self, pack_id: &str) -> anyhow::Result<Option<ToPack>> {
        let row = self.pack(pack_id).await?;
        let Some(row) = row.filter(|row| row.state == PackState::Making) else {
            return Ok(None);
        };
        let agent = &row.agent_id;
        let seal = sqlx::query(
            "SELECT made_name, covers_run, covers_turn FROM trace.save_point \
             WHERE agent_id = $1 AND digest = $2",
        )
        .bind(agent)
        .bind(&row.seal)
        .fetch_optional(&self.pool)
        .await?;
        let before_seal = sqlx::query_scalar("SELECT seal FROM trace.pack WHERE pack_id = $1")
            .bind(&row.before)
            .fetch_optional(&self.pool)
            .await?;
        let mut runs = Vec::new();
        for (feed_id, run_n) in self.runs_of_pack(pack_id).await? {
            let found = sqlx::query("SELECT * FROM trace.run WHERE feed_id = $1 AND run_n = $2")
                .bind(&feed_id)
                .bind(run_n as i64)
                .fetch_one(&self.pool)
                .await?;
            let run = super::catch::run_of(&found);
            let mut save_points: Vec<String> = sqlx::query_scalar(
                "SELECT digest FROM trace.save_point WHERE agent_id = $1 AND made_feed = $2 \
                 AND made_run = $3 ORDER BY made_line",
            )
            .bind(agent)
            .bind(&feed_id)
            .bind(run_n as i64)
            .fetch_all(&self.pool)
            .await?;
            // A save point that an earlier run made first is in the list there.
            let last = run.facts.last_save_point.as_ref().map(|(digest, _)| digest);
            save_points.extend(last.filter(|last| !save_points.contains(last)).cloned());
            let reset = sqlx::query_scalar(
                "SELECT r.reset_reason FROM trace.run r JOIN trace.feed f USING (feed_id) \
                 WHERE f.agent_id = $1 AND r.reset_run = $2 ORDER BY f.place, r.run_n LIMIT 1",
            )
            .bind(agent)
            .bind(&run.run_id)
            .fetch_optional(&self.pool)
            .await?;
            let breaks = sqlx::query(
                "SELECT n, kind, said, bytes, sha256 FROM trace.break \
                 WHERE feed_id = $1 AND n BETWEEN $2 AND $3 ORDER BY n, break_id",
            )
            .bind(&feed_id)
            .bind(run_n as i64)
            .bind(run.last_n as i64)
            .fetch_all(&self.pool)
            .await?;
            let after = sqlx::query_scalar(
                "SELECT coalesce((SELECT r.first_prev FROM trace.run r WHERE r.feed_id = f.feed_id \
                 AND r.run_n = $2 + 1 AND r.file_bytes > 0 AND NOT EXISTS (SELECT 1 FROM trace.break b \
                 WHERE b.feed_id = f.feed_id AND b.n = r.run_n AND b.kind = 'chain')), \
                 CASE WHEN f.last_n = $2 THEN f.last_hash END) \
                 FROM trace.feed f WHERE f.feed_id = $1",
            )
            .bind(&feed_id)
            .bind(run.last_n as i64)
            .fetch_one(&self.pool)
            .await?;
            runs.push(PackRun {
                after,
                run,
                save_points,
                reset,
                breaks: breaks.iter().map(super::catch::break_of).collect(),
            });
        }
        let feeds: Vec<(String, String, i32)> = sqlx::query_as(
            "SELECT DISTINCT f.feed_id, f.instance, f.place FROM trace.pack_run p \
             JOIN trace.feed f USING (feed_id) WHERE p.pack_id = $1 ORDER BY f.place",
        )
        .bind(pack_id)
        .fetch_all(&self.pool)
        .await?;
        let dropped = sqlx::query(
            "WITH at AS (SELECT p.pack_id, f.place, p.run_n FROM trace.pack_run p \
             JOIN trace.feed f USING (feed_id)) \
             SELECT r.* FROM trace.run r JOIN trace.feed f USING (feed_id) \
             WHERE f.agent_id = $1 AND r.dropped_at IS NOT NULL \
             AND (f.place, r.run_n) < (SELECT place, run_n FROM at WHERE pack_id = $2 \
             ORDER BY place DESC, run_n DESC LIMIT 1) \
             AND ($3::text IS NULL OR (f.place, r.run_n) > (SELECT place, run_n FROM at \
             WHERE pack_id = $3 ORDER BY place DESC, run_n DESC LIMIT 1)) \
             ORDER BY f.place, r.run_n",
        )
        .bind(agent)
        .bind(pack_id)
        .bind(&row.before)
        .fetch_all(&self.pool)
        .await?;
        let n = |v: Option<i64>| v.map(|v| v as u64);
        Ok(Some(ToPack {
            seal_name: seal.as_ref().and_then(|s| s.get("made_name")),
            covers: seal.as_ref().map_or((None, None), |s| {
                (s.get("covers_run"), n(s.get("covers_turn")))
            }),
            before_seal,
            runs,
            feeds: feeds
                .into_iter()
                .map(|(f, i, p)| (f, i, p as u64))
                .collect(),
            dropped: dropped.iter().map(super::catch::run_of).collect(),
            row,
        }))
    }

    /// The runs a pack was begun for, by their feed's place and their line.
    pub async fn runs_of_pack(&self, pack_id: &str) -> anyhow::Result<Vec<RunKey>> {
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT p.feed_id, p.run_n FROM trace.pack_run p JOIN trace.feed f USING (feed_id) \
             WHERE p.pack_id = $1 ORDER BY f.place, p.run_n",
        )
        .bind(pack_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(f, n)| (f, n as u64)).collect())
    }

    /// **Step 6 of a pack, its one transaction** (Spec 7.13): the pack is
    /// sealed with its file's length and SHA-256, each run's row names it,
    /// and the audit has the outcome. Answers false, with nothing written,
    /// where the pack is no longer being made, or a run is dropped or no
    /// longer as long as what was packed.
    pub async fn seal_pack(
        &self,
        pack_id: &str,
        bytes: u64,
        sha256: &str,
        runs: &[PackedAs],
    ) -> anyhow::Result<bool> {
        let begun = self.runs_of_pack(pack_id).await?.len();
        let mut tx = self.pool.begin().await?;
        let record: Option<String> = sqlx::query_scalar(
            "UPDATE trace.pack SET state = 'sealed', bytes = $2, sha256 = $3, \
             sealed_at = clock_timestamp() WHERE pack_id = $1 AND state = 'making' \
             RETURNING record",
        )
        .bind(pack_id)
        .bind(i64::try_from(bytes)?)
        .bind(sha256)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(record) = record.filter(|_| begun == runs.len()) else {
            return Ok(false);
        };
        for run in runs {
            let named = sqlx::query(
                "UPDATE trace.run r SET pack_id = $1, packed_sha256 = $5, packed_last_hash = $6 \
                 FROM trace.pack_run p WHERE p.pack_id = $1 AND p.feed_id = r.feed_id \
                 AND p.run_n = r.run_n AND r.feed_id = $2 AND r.run_n = $3 \
                 AND r.file_bytes = $4 AND r.dropped_at IS NULL AND r.pack_id IS NULL",
            )
            .bind(pack_id)
            .bind(&run.feed_id)
            .bind(run.run_n as i64)
            .bind(i64::try_from(run.length)?)
            .bind(&run.sha256)
            .bind(&run.last_hash)
            .execute(&mut *tx)
            .await?;
            if named.rows_affected() != 1 {
                return Ok(false);
            }
        }
        super::commit::commit_with_outcome(tx, "trace pack", self, &record)
            .await
            .context("a pack's seal")?;
        Ok(true)
    }

    /// **A pack that is not made** (Spec 7.13), with the reason and the
    /// audit's failed outcome. Its runs stay loose. `remove` takes its files
    /// away while its row is held, so no file of a pack that another try
    /// sealed is ever taken. Answers false where it is no longer being made,
    /// and nothing is removed then.
    pub async fn pack_not_made(
        &self,
        pack_id: &str,
        why: &str,
        remove: impl FnOnce() -> std::io::Result<()>,
    ) -> anyhow::Result<bool> {
        let mut tx = self.pool.begin().await?;
        let record: Option<String> = sqlx::query_scalar(
            "UPDATE trace.pack SET state = 'not_made', why = $2 \
             WHERE pack_id = $1 AND state = 'making' RETURNING record",
        )
        .bind(pack_id)
        .bind(why)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(record) = record else {
            return Ok(false);
        };
        remove()?;
        Store::audit_failed_in(&mut tx, &record).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// **The packs of every agent that a start or step 7 looks at**: those
    /// being made, and those sealed, their files there or missing.
    pub async fn packs_standing(&self) -> anyhow::Result<Vec<PackRow>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM trace.pack WHERE state <> 'not_made' \
             ORDER BY agent_id, count"
        )))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(pack_of).collect())
    }

    /// The runs of a sealed pack as their rows keep them.
    pub async fn packed_as(&self, pack_id: &str) -> anyhow::Result<Vec<PackedAs>> {
        let rows = sqlx::query(
            "SELECT feed_id, run_n, file_bytes, packed_sha256, packed_last_hash \
             FROM trace.run WHERE pack_id = $1 ORDER BY feed_id, run_n",
        )
        .bind(pack_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|row| PackedAs {
                feed_id: row.get("feed_id"),
                run_n: row.get::<i64, _>("run_n") as u64,
                length: row.get::<i64, _>("file_bytes") as u64,
                sha256: row.get("packed_sha256"),
                last_hash: row.get("packed_last_hash"),
            })
            .collect())
    }

    /// **Whether a sealed pack's file is there**, as a start or step 7 found
    /// it. Answers whether that is news.
    pub async fn pack_is_there(&self, pack_id: &str, there: bool) -> anyhow::Result<bool> {
        let said = sqlx::query(
            "UPDATE trace.pack SET state = CASE WHEN $2 THEN 'sealed' ELSE 'missing' END, \
             missing_since = CASE WHEN $2 THEN NULL ELSE clock_timestamp() END \
             WHERE pack_id = $1 AND state = CASE WHEN $2 THEN 'missing' ELSE 'sealed' END",
        )
        .bind(pack_id)
        .bind(there)
        .execute(&self.pool)
        .await?;
        Ok(said.rows_affected() == 1)
    }

    /// Step 7's end: the loose files of the pack's runs are gone.
    pub async fn loose_files_gone(&self, pack_id: &str) -> anyhow::Result<()> {
        sqlx::query(
            "UPDATE trace.pack SET loose_gone_at = clock_timestamp() \
             WHERE pack_id = $1 AND state = 'sealed' AND loose_gone_at IS NULL",
        )
        .bind(pack_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **A sealed pack whose file is not there or is another, and whose runs'
    /// loose files are there** (Spec 7.13), also where step 7 had removed them
    /// and a copy brought them back: its runs are loose again, and
    /// `remove` takes what stands at its place. Its audit record keeps the
    /// outcome it had, since the pack was made.
    pub async fn unpack(
        &self,
        pack_id: &str,
        why: &str,
        remove: impl FnOnce() -> std::io::Result<()>,
    ) -> anyhow::Result<bool> {
        let mut tx = self.pool.begin().await?;
        let taken = sqlx::query(
            "UPDATE trace.pack SET state = 'not_made', why = $2, missing_since = NULL \
             WHERE pack_id = $1 AND state IN ('sealed', 'missing')",
        )
        .bind(pack_id)
        .bind(why)
        .execute(&mut *tx)
        .await?;
        if taken.rows_affected() != 1 {
            return Ok(false);
        }
        remove()?;
        sqlx::query(
            "UPDATE trace.run SET pack_id = NULL, packed_sha256 = NULL, packed_last_hash = NULL \
             WHERE pack_id = $1",
        )
        .bind(pack_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }
}
