//! **The catch's catalog** (Spec 7.11, migration `0080`): the feeds, their
//! runs and their breaks, the index of the files under `trace_store` that
//! hold the lines' bytes. The catch (`link::catch`) writes it; nothing else
//! does. A commit names the lines written and synced, so a line the catalog
//! names is one the server may acknowledge.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use sqlx::Row;

use super::{AgentId, Store};
use crate::trace_facts::{Changes, Point, Replay, ReplayKind, Reset, RunFacts};

/// One feed's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedRow {
    pub feed_id: String,
    pub agent_id: String,
    pub instance: String,
    pub place: i32,
    pub began_at: DateTime<Utc>,
    pub last_n: u64,
    pub last_hash: Option<String>,
    pub last_body: Option<String>,
    pub last_at: Option<DateTime<Utc>>,
    pub feed_bytes: u64,
    pub last_idle_next: Option<u64>,
    pub last_idle_at: Option<DateTime<Utc>>,
    pub joined: Option<String>,
    pub closed: bool,
    /// **A closed feed's own file dropped with the last of its runs**
    /// (migration `0082`): its last line, that line's hash and its body's
    /// name; none where no drop took the feed's own lines, and always none
    /// on an open feed.
    pub own_dropped: Option<(u64, String, String)>,
}

/// One run's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRow {
    pub feed_id: String,
    pub run_n: u64,
    pub buffer: Option<u64>,
    pub on_full: Option<String>,
    pub started: Option<String>,
    pub run_id: Option<String>,
    pub first_prev: String,
    pub last_n: u64,
    pub end_reason: Option<String>,
    pub end_hash: Option<String>,
    pub closed: bool,
    pub file_bytes: u64,
    /// **The first line that says the agent's state stopped** (migration
    /// `0088`), none where no line of the run does.
    pub state_lost: Option<u64>,
    /// **What the run's lines say** (Spec 7.13, migration `0089`).
    pub facts: RunFacts,
    /// **Who dropped the run's trace and when** (migration `0082`): its file
    /// is then gone by its row, which is kept.
    pub dropped: Option<RunDrop>,
    /// **The pack that holds the run** (Spec 7.13, migration `0092`), once it
    /// is sealed: no reader needs its loose file from then on.
    pub packed: Option<Packed>,
}

/// **What a packed run's row keeps of it.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packed {
    pub pack_id: String,
    /// Of its whole file.
    pub sha256: String,
    /// The hash of its last line, which the next line's `prev` names.
    pub last_hash: String,
}

/// **A run's drop**, as its row names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunDrop {
    pub by: String,
    pub at: DateTime<Utc>,
    /// The dropper's current name, where the read joins it (the trace
    /// store's page).
    pub name: Option<String>,
    /// The hash of its last line, where it went with its pack (Spec 7.13): it
    /// may have no `end` whose hash would say it.
    pub last_hash: Option<String>,
}

impl RunRow {
    /// **Whether the run is closed**, which a drop asks: its `end` caught,
    /// or its feed closed at a new instance with none.
    pub fn is_closed(&self) -> bool {
        self.end_reason.is_some() || self.closed
    }

    /// **Whether the run can be dropped** (Spec 7.11): its `end` caught, or
    /// its feed closed. A run closed by the next `run` line with no `end`
    /// keeps no last line's hash, so while its feed is open the start would
    /// have no floor for the lines it held, and could set the feed back below
    /// them and ask them again; a closed feed is never set back. **A packed
    /// run is not dropped by itself** (Spec 7.13). Rows dropped under the
    /// earlier rule are read as they stand: none was written outside a test
    /// database.
    pub fn droppable(&self, feed_closed: bool) -> bool {
        self.dropped.is_none()
            && self.packed.is_none()
            && (self.end_reason.is_some() || feed_closed)
    }
}

/// **A drop's answer from its transaction** (Spec 7.11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    /// The row is marked; `own`, the last line of a closed feed whose own
    /// file went with this run, the last of the feed's runs.
    Done { own: Option<u64> },
    /// The session or the `operator` grant ended before the drop.
    AuthorityGone,
    /// The run is not closed.
    NotClosed,
    /// Another drop took the run first.
    Already,
    /// The run is in a pack, or in one that is being made.
    InPack,
    /// A conversation began since the person was told what goes with it.
    Changed,
}

/// **A person's drop of a run's trace**, the audit's first record of it,
/// `first`, written.
#[derive(Debug, Clone)]
pub struct Dropping {
    pub feed_id: String,
    pub run_n: u64,
    pub session_id: i64,
    pub person: String,
    pub first: String,
    /// The conversations that they were told of, where any was looked at.
    pub told: Option<Looked>,
}

/// **The conversations that a person was told of** before they let a trace go
/// (Spec 7.13), each by its feed's place and its `run` line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Looked {
    /// Every one behind this was looked at.
    pub after: (i32, u64),
    /// With its last line where it may still say what it stands under: it had
    /// neither recalled its standing instructions nor begun a turn.
    pub runs: HashMap<(i32, u64), Option<u64>>,
}

/// One break, kept and said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakRow {
    pub n: u64,
    pub kind: &'static str,
    pub said: String,
    pub bytes: Option<u64>,
    pub sha256: Option<String>,
}

/// **What one commit names** (one transaction): the feed's last line
/// written and synced, its file's length, each run it touched, each break
/// it holds, and the last `idle` relayed.
#[derive(Debug, Clone, Default)]
pub struct Commit {
    pub last: Option<(u64, String, String, DateTime<Utc>)>,
    pub feed_bytes: Option<u64>,
    pub runs: Vec<RunRow>,
    pub breaks: Vec<BreakRow>,
    /// What the lines say of save points, each with its run's `run` line.
    pub points: Vec<(u64, Point)>,
    pub idle: Option<(u64, DateTime<Utc>)>,
}

/// **That run `r` of feed `f` is finished**, so no line of it can still come
/// (Spec 7.13). A later run finishes an earlier one only where its `run` line
/// is within what the feed holds: a feed set back keeps the later run's row
/// while the earlier one's lines come again.
pub(super) const FINISHED: &str = "(r.end_reason IS NOT NULL OR r.closed OR f.closed_at IS NOT NULL \
     OR EXISTS (SELECT 1 FROM trace.run l WHERE l.feed_id = r.feed_id \
     AND l.run_n > r.run_n AND l.run_n <= f.last_n))";

/// **Whether each line of the run `r` follows the one before it**, by its file
/// where that was read. None where breaks that were not kept each by itself
/// may be this run's, by a row that counts them, whose last line stands in its
/// sentence.
pub(super) const FOLLOWS: &str = "coalesce(r.follows, CASE WHEN NOT EXISTS (SELECT 1 FROM trace.break c \
     WHERE c.feed_id = r.feed_id AND c.n <= r.last_n \
     AND c.said LIKE 'breaks not kept each by itself: %' \
     AND coalesce(substring(c.said FROM ' to line ([0-9]+): ')::bigint, r.last_n) >= r.run_n) \
     THEN true END)";

/// The hash of the last line of the run `r` of the feed `f`, as the line after
/// it names it, where that line is held and is no break of the chain itself. One
/// that a count of breaks reaches may be.
pub(super) const LAST_HASH: &str = "coalesce((SELECT l.first_prev FROM trace.run l \
     WHERE l.feed_id = f.feed_id AND l.run_n = r.last_n + 1 AND l.file_bytes > 0 \
     AND NOT EXISTS (SELECT 1 FROM trace.break b \
     WHERE b.feed_id = f.feed_id AND (b.n = l.run_n AND b.kind = 'chain' \
     OR b.n <= l.run_n AND b.said LIKE 'breaks not kept each by itself: %' \
     AND coalesce(substring(b.said FROM ' to line ([0-9]+): ')::bigint, l.run_n) >= l.run_n))), \
     CASE WHEN f.last_n = r.last_n THEN f.last_hash END)";

const FEED_COLUMNS: &str = "feed_id, agent_id, instance, place, began_at, last_n, last_hash, \
     last_body, last_at, feed_bytes, last_idle_next, last_idle_at, joined, closed_at IS NOT NULL AS closed, \
     own_dropped_n, own_dropped_hash, own_dropped_body";

fn feed_of(row: &sqlx::postgres::PgRow) -> FeedRow {
    let n = |c: &str| row.get::<i64, _>(c) as u64;
    FeedRow {
        feed_id: row.get("feed_id"),
        agent_id: row.get("agent_id"),
        instance: row.get("instance"),
        place: row.get("place"),
        began_at: row.get("began_at"),
        last_n: n("last_n"),
        last_hash: row.get("last_hash"),
        last_body: row.get("last_body"),
        last_at: row.get("last_at"),
        feed_bytes: n("feed_bytes"),
        last_idle_next: row
            .get::<Option<i64>, _>("last_idle_next")
            .map(|v| v as u64),
        last_idle_at: row.get("last_idle_at"),
        joined: row.get("joined"),
        closed: row.get("closed"),
        own_dropped: match (
            row.get::<Option<i64>, _>("own_dropped_n"),
            row.get::<Option<String>, _>("own_dropped_hash"),
            row.get::<Option<String>, _>("own_dropped_body"),
        ) {
            (Some(n), Some(hash), Some(body)) => Some((n as u64, hash, body)),
            _ => None,
        },
    }
}

/// **The trace store's page's bounds** (Spec 7.11): the feeds a page
/// shows, the latest first, with a link to older ones; and the latest runs
/// and breaks of each feed it shows, with a count of the rest.
pub const FEEDS_SHOWN: i64 = 20;
pub const RUNS_SHOWN: i64 = 100;
pub const BREAKS_SHOWN: i64 = 100;

pub(super) fn break_of(r: &sqlx::postgres::PgRow) -> BreakRow {
    BreakRow {
        n: r.get::<i64, _>("n") as u64,
        kind: match r.get::<String, _>("kind").as_str() {
            "skipped" => "skipped",
            "gone" => "gone",
            "chain" => "chain",
            "twice" => "twice",
            "gap" => "gap",
            "lost" => "lost",
            _ => "malformed",
        },
        said: r.get("said"),
        bytes: r.get::<Option<i64>, _>("bytes").map(|v| v as u64),
        sha256: r.get("sha256"),
    }
}

pub(super) fn run_of(row: &sqlx::postgres::PgRow) -> RunRow {
    RunRow {
        feed_id: row.get("feed_id"),
        run_n: row.get::<i64, _>("run_n") as u64,
        buffer: row.get::<Option<i64>, _>("buffer").map(|v| v as u64),
        on_full: row.get("on_full"),
        started: row.get("started"),
        run_id: row.get("run_id"),
        first_prev: row.get("first_prev"),
        last_n: row.get::<i64, _>("last_n") as u64,
        end_reason: row.get("end_reason"),
        end_hash: row.get("end_hash"),
        closed: row.get("closed"),
        file_bytes: row.get::<i64, _>("file_bytes") as u64,
        state_lost: row.get::<Option<i64>, _>("state_lost").map(|v| v as u64),
        facts: facts_of(row),
        dropped: match (
            row.get::<Option<String>, _>("dropped_by"),
            row.get::<Option<DateTime<Utc>>, _>("dropped_at"),
        ) {
            (Some(by), Some(at)) => Some(RunDrop {
                by,
                at,
                name: row
                    .try_get::<Option<String>, _>("dropped_name")
                    .ok()
                    .flatten(),
                last_hash: row.get("dropped_last_hash"),
            }),
            _ => None,
        },
        packed: row
            .get::<Option<String>, _>("pack_id")
            .map(|pack_id| Packed {
                pack_id,
                sha256: row.get("packed_sha256"),
                last_hash: row.get("packed_last_hash"),
            }),
    }
}

fn facts_of(row: &sqlx::postgres::PgRow) -> RunFacts {
    let n = |c: &str| row.get::<Option<i64>, _>(c).map(|v| v as u64);
    let text = |c: &str| row.get::<Option<String>, _>(c);
    RunFacts {
        load_line: n("load_line"),
        from_save_point: text("from_save_point"),
        reset: text("reset_run")
            .zip(text("reset_reason"))
            .map(|(run, reason)| Reset { run, reason }),
        changes: text("changes_run").and_then(|run| {
            Some(Changes {
                run,
                count: n("changes_count")?,
                sequence: n("changes_sequence")?,
            })
        }),
        last_save_point: text("last_save_point").zip(n("last_save_point_line")),
        unload: n("unload_line").zip(row.get::<Option<DateTime<Utc>>, _>("unload_at")),
        replay: text("replay")
            .as_deref()
            .and_then(ReplayKind::of_word)
            .map(|kind| Replay {
                kind,
                source: text("replayed_run").zip(n("replayed_through")),
            }),
    }
}

/// The facts' columns, in the order [`bind_facts`] binds them.
const FACT_COLUMNS: &str = "load_line, from_save_point, reset_run, reset_reason, changes_run, \
     changes_count, changes_sequence, last_save_point, last_save_point_line, unload_line, unload_at, \
     replay, replayed_run, replayed_through";

type Query<'q> = sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments>;

fn bind_facts<'q>(query: Query<'q>, f: &'q RunFacts) -> Query<'q> {
    let n = |v: u64| v as i64;
    let source = f.replay.as_ref().and_then(|r| r.source.as_ref());
    query
        .bind(f.load_line.map(n))
        .bind(&f.from_save_point)
        .bind(f.reset.as_ref().map(|r| &r.run))
        .bind(f.reset.as_ref().map(|r| &r.reason))
        .bind(f.changes.as_ref().map(|c| &c.run))
        .bind(f.changes.as_ref().map(|c| n(c.count)))
        .bind(f.changes.as_ref().map(|c| n(c.sequence)))
        .bind(f.last_save_point.as_ref().map(|p| &p.0))
        .bind(f.last_save_point.as_ref().map(|p| n(p.1)))
        .bind(f.unload.map(|u| n(u.0)))
        .bind(f.unload.map(|u| u.1))
        .bind(f.replay.as_ref().map(|r| r.kind.word()))
        .bind(source.map(|s| &s.0))
        .bind(source.map(|s| n(s.1)))
}

/// **One line's word of a save point, into the list** (Spec 7.13), in the
/// transaction that names the line. A save point is one row: the earliest
/// making and the earliest hearing stand, by the feed's place and the line,
/// so a line written twice changes nothing. A making's position replaces a
/// hearing's; a hearing fills only what is empty.
async fn keep_point(
    tx: &mut sqlx::PgConnection,
    feed_id: &str,
    run_n: u64,
    point: &Point,
) -> anyhow::Result<()> {
    let (run_n, line) = (run_n as i64, point.line as i64);
    let (name, at) = point.made.clone().unzip();
    let sequence = point.sequence.map(|v| v as i64);
    let turn = point.turn.map(|v| v as i64);
    let (insert, update) = if point.made.is_some() {
        (
            "INSERT INTO trace.save_point (agent_id, digest, made_feed, made_run, made_line, \
             made_name, made_at, covers_run, covers_sequence, covers_turn) \
             SELECT agent_id, $2, $1, $3, $4, $5, $6, $7, $8, $9 FROM trace.feed \
             WHERE feed_id = $1 ON CONFLICT (agent_id, digest) DO NOTHING",
            "UPDATE trace.save_point s SET made_feed = $1, made_run = $3, made_line = $4, \
             made_name = $5, made_at = $6, covers_run = coalesce($7, s.covers_run), \
             covers_sequence = coalesce($8, s.covers_sequence), \
             covers_turn = coalesce($9, s.covers_turn) FROM trace.feed f \
             WHERE f.feed_id = $1 AND s.agent_id = f.agent_id AND s.digest = $2 \
             AND (s.made_line IS NULL OR (f.place, $4) < \
             ((SELECT place FROM trace.feed WHERE feed_id = s.made_feed), s.made_line))",
        )
    } else {
        (
            "INSERT INTO trace.save_point (agent_id, digest, heard_feed, heard_run, heard_line, \
             covers_run, covers_sequence, covers_turn) \
             SELECT agent_id, $2, $1, $3, $4, $7, $8, $9 FROM trace.feed \
             WHERE feed_id = $1 AND $5::text IS NULL AND $6::timestamptz IS NULL \
             ON CONFLICT (agent_id, digest) DO NOTHING",
            "UPDATE trace.save_point s SET heard_feed = $1, heard_run = $3, heard_line = $4, \
             covers_run = coalesce(s.covers_run, $7), \
             covers_sequence = coalesce(s.covers_sequence, $8), \
             covers_turn = coalesce(s.covers_turn, $9) FROM trace.feed f \
             WHERE f.feed_id = $1 AND s.agent_id = f.agent_id AND s.digest = $2 \
             AND $5::text IS NULL AND $6::timestamptz IS NULL \
             AND (s.heard_line IS NULL OR (f.place, $4) < \
             ((SELECT place FROM trace.feed WHERE feed_id = s.heard_feed), s.heard_line))",
        )
    };
    for statement in [insert, update] {
        sqlx::query(statement)
            .bind(feed_id)
            .bind(&point.digest)
            .bind(run_n)
            .bind(line)
            .bind(&name)
            .bind(at)
            .bind(&point.run)
            .bind(sequence)
            .bind(turn)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

/// **The lines past a set-back's ends, taken back from the list** (Spec
/// 7.13), after the runs' rows carry their new ends: a row both of whose
/// lines are gone is removed, and another loses only the part that is. The
/// position it covers stays: it is the save point's own, and the line that is
/// left names the same bytes.
async fn unsay_points(tx: &mut sqlx::PgConnection, feed_id: &str) -> anyhow::Result<()> {
    const PAST: &str = "(SELECT last_n FROM trace.run r WHERE r.feed_id = p.";
    let made = format!("p.made_line > {PAST}made_feed AND r.run_n = p.made_run)");
    let heard = format!("p.heard_line > {PAST}heard_feed AND r.run_n = p.heard_run)");
    for statement in [
        format!(
            "DELETE FROM trace.save_point p WHERE (p.made_feed = $1 OR p.heard_feed = $1) \
             AND (p.made_line IS NULL OR {made}) AND (p.heard_line IS NULL OR {heard})"
        ),
        format!(
            "UPDATE trace.save_point p SET made_feed = NULL, made_run = NULL, made_line = NULL, \
             made_name = NULL, made_at = NULL WHERE p.made_feed = $1 AND {made}"
        ),
        format!(
            "UPDATE trace.save_point p SET heard_feed = NULL, heard_run = NULL, \
             heard_line = NULL WHERE p.heard_feed = $1 AND {heard}"
        ),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(statement))
            .bind(feed_id)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

/// **A finished run whose file is to be read** (Spec 7.13), as it stood when it
/// was chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadRun {
    pub agent_id: String,
    pub feed_id: String,
    pub run_n: u64,
    pub last_n: u64,
    pub file_bytes: u64,
    /// The hash of the line before its first.
    pub first_prev: String,
    /// The hash of its last line, where the catalog knows it.
    pub last_hash: Option<String>,
    /// The first line of each hole that a break names.
    pub holes: Vec<u64>,
}

/// **The join's sentence** (Spec 7.11): what Weaver Web saw of the lines
/// between `before`, the earlier feed, and the next, never that nothing was
/// lost. `load_after_idle` is the first `load` answered after the earlier
/// feed's last `idle`, `load_after_last` the first after its last line.
pub fn join_said(
    before: &FeedRow,
    load_after_idle: Option<DateTime<Utc>>,
    load_after_last: Option<DateTime<Utc>>,
) -> String {
    let ended = before.last_body.as_deref() == Some("end");
    let idle_after = before.last_idle_next == Some(before.last_n + 1);
    if ended && idle_after && load_after_idle.is_none() {
        return "No loss seen".to_owned();
    }
    let mut seen = Vec::new();
    if let Some(next) = before.last_idle_next
        && next > before.last_n + 1
    {
        seen.push(format!(
            "lines {} to {} of instance {} were not caught",
            before.last_n + 1,
            next - 1,
            before.instance
        ));
    }
    if let Some(at) = load_after_last {
        seen.push(format!(
            "at least the run a load answered at {} opened",
            at.format("%Y-%m-%d %H:%M:%S UTC")
        ));
    }
    if seen.is_empty() {
        seen.push("an unknown number of lines".to_owned());
    }
    seen.join("; ")
}

impl Store {
    /// **The latest feed of every agent**, by place: the one the catch
    /// carries on, and the one each opening of the plane names.
    pub async fn latest_feeds(&self) -> anyhow::Result<Vec<FeedRow>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT DISTINCT ON (agent_id) {FEED_COLUMNS} FROM trace.feed \
             ORDER BY agent_id, place DESC"
        )))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(feed_of).collect())
    }

    /// The agent's latest feed, none where it has none.
    pub async fn latest_feed(&self, agent: &AgentId) -> anyhow::Result<Option<FeedRow>> {
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {FEED_COLUMNS} FROM trace.feed WHERE agent_id = $1 \
             ORDER BY place DESC LIMIT 1"
        )))
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.as_ref().map(feed_of))
    }

    /// **Whether the agent's service named this instance before** (Spec
    /// 7.11): a feed of it stands, the latest or an earlier one.
    pub async fn named_before(&self, agent: &AgentId, instance: &str) -> anyhow::Result<bool> {
        let of = "SELECT EXISTS (SELECT 1 FROM trace.feed WHERE agent_id = $1 AND instance = $2)";
        let asked = sqlx::query_scalar(of).bind(agent.as_str()).bind(instance);
        Ok(asked.fetch_one(&self.pool).await?)
    }

    /// **The agent's feeds, the latest first, at most [`FEEDS_SHOWN`]**
    /// (Spec 7.11), for the trace store's page: those before `before` by
    /// place where it is named, and whether older ones stand past them.
    pub async fn feeds_shown(
        &self,
        agent: &AgentId,
        before: Option<i32>,
    ) -> anyhow::Result<(Vec<FeedRow>, bool)> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {FEED_COLUMNS} FROM trace.feed WHERE agent_id = $1 \
             AND ($2::integer IS NULL OR place < $2) ORDER BY place DESC LIMIT $3"
        )))
        .bind(agent.as_str())
        .bind(before)
        .bind(FEEDS_SHOWN + 1)
        .fetch_all(&self.pool)
        .await?;
        let older = rows.len() as i64 > FEEDS_SHOWN;
        Ok((
            rows.iter()
                .take(FEEDS_SHOWN as usize)
                .map(feed_of)
                .collect(),
            older,
        ))
    }

    /// **The feeds' runs, the latest [`RUNS_SHOWN`] of each in order, and
    /// each feed's count of runs** (Spec 7.11), in one read, a dropped
    /// run's dropper named in it.
    pub async fn runs_shown(
        &self,
        feeds: &[String],
    ) -> anyhow::Result<HashMap<String, (Vec<RunRow>, u64)>> {
        let rows = sqlx::query(
            "SELECT * FROM (SELECT r.*, p.name AS dropped_name, \
             row_number() OVER (PARTITION BY r.feed_id ORDER BY r.run_n DESC) AS shown, \
             count(*) OVER (PARTITION BY r.feed_id) AS every \
             FROM trace.run r LEFT JOIN person p ON p.person_id = r.dropped_by \
             WHERE r.feed_id = ANY($1::text[])) runs \
             WHERE shown <= $2 ORDER BY feed_id, run_n",
        )
        .bind(feeds)
        .bind(RUNS_SHOWN)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, (Vec<RunRow>, u64)> = HashMap::new();
        for row in &rows {
            let run = run_of(row);
            let every = row.get::<i64, _>("every") as u64;
            let entry = out.entry(run.feed_id.clone()).or_default();
            entry.1 = every;
            entry.0.push(run);
        }
        Ok(out)
    }

    /// **The feeds' breaks, the latest [`BREAKS_SHOWN`] of each in the order
    /// kept, and each feed's count of breaks** (Spec 7.11), in one read.
    pub async fn breaks_shown(
        &self,
        feeds: &[String],
    ) -> anyhow::Result<HashMap<String, (Vec<BreakRow>, u64)>> {
        let rows = sqlx::query(
            "SELECT feed_id, n, kind, said, bytes, sha256, every FROM (SELECT b.*, \
             row_number() OVER (PARTITION BY feed_id ORDER BY break_id DESC) AS shown, \
             count(*) OVER (PARTITION BY feed_id) AS every \
             FROM trace.break b WHERE feed_id = ANY($1::text[])) breaks \
             WHERE shown <= $2 ORDER BY feed_id, break_id",
        )
        .bind(feeds)
        .bind(BREAKS_SHOWN)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, (Vec<BreakRow>, u64)> = HashMap::new();
        for row in &rows {
            let entry = out.entry(row.get("feed_id")).or_default();
            entry.1 = row.get::<i64, _>("every") as u64;
            entry.0.push(break_of(row));
        }
        Ok(out)
    }

    /// **The agent's runs that still have a file, newest first**: by their
    /// feed's place, then their `run` line, both descending, at most
    /// `limit` of them after the run `after` names, each with its feed's
    /// place to name it by. A dropped run is left out: it has no file.
    pub async fn runs_newest(
        &self,
        agent: &AgentId,
        after: Option<(i32, u64)>,
        limit: i64,
    ) -> anyhow::Result<Vec<(i32, RunRow)>> {
        let rows = sqlx::query(
            "SELECT r.*, f.place FROM trace.run r JOIN trace.feed f USING (feed_id) \
             WHERE f.agent_id = $1 AND r.dropped_at IS NULL AND r.replay IS NULL \
             AND ($2::integer IS NULL OR (f.place, r.run_n) < ($2, $3::bigint)) \
             ORDER BY f.place DESC, r.run_n DESC LIMIT $4",
        )
        .bind(agent.as_str())
        .bind(after.map(|a| a.0))
        .bind(after.map(|a| i64::try_from(a.1)).transpose()?)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|row| (row.get::<i32, _>("place"), run_of(row)))
            .collect())
    }

    /// **The agent's run that calls itself `run`**, with its feed's place,
    /// where its trace still stands. A dropped one has no file, and a replay
    /// is no conversation (Spec 7.13).
    pub async fn run_called(
        &self,
        agent: &AgentId,
        run: &str,
    ) -> anyhow::Result<Option<(i32, RunRow)>> {
        let row = sqlx::query(
            "SELECT r.*, f.place FROM trace.run r JOIN trace.feed f USING (feed_id) \
             WHERE f.agent_id = $1 AND r.run_id = $2 AND r.dropped_at IS NULL \
             AND r.replay IS NULL \
             ORDER BY f.place DESC, r.run_n DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .bind(run)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| (row.get::<i32, _>("place"), run_of(&row))))
    }

    /// **The agent's run that calls itself `run`, whatever it is**: a replay
    /// and a run whose trace was dropped too, one that stands before one that
    /// does not.
    pub async fn run_named(&self, agent: &AgentId, run: &str) -> anyhow::Result<Option<RunRow>> {
        let row = sqlx::query(
            "SELECT r.* FROM trace.run r JOIN trace.feed f USING (feed_id) \
             WHERE f.agent_id = $1 AND r.run_id = $2 \
             ORDER BY r.dropped_at IS NOT NULL, f.place DESC, r.run_n DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .bind(run)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.as_ref().map(run_of))
    }

    /// **The replays of the agent's run `run`**, newest first, at most
    /// `limit`: each run that was fed again from it, whose trace still stands,
    /// and the turn that it went to (Spec 6.7). One that played on is none.
    pub async fn replays_of(
        &self,
        agent: &AgentId,
        run: &str,
        limit: i64,
    ) -> anyhow::Result<Vec<(u64, RunRow)>> {
        let rows = sqlx::query(
            "SELECT r.* FROM trace.run r JOIN trace.feed f USING (feed_id) \
             WHERE f.agent_id = $1 AND r.replay = $2 AND r.replayed_run = $3 \
             AND r.replayed_through IS NOT NULL \
             AND r.dropped_at IS NULL ORDER BY f.place DESC, r.run_n DESC LIMIT $4",
        )
        .bind(agent.as_str())
        .bind(ReplayKind::Replay.word())
        .bind(run)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        let through = |row: &sqlx::postgres::PgRow| row.get::<i64, _>("replayed_through") as u64;
        Ok(rows.iter().map(|row| (through(row), run_of(row))).collect())
    }

    /// **The newest run that played on from the turn `through` of the agent's
    /// run `run`**, with its feed's place, where its trace still stands.
    pub async fn played_on(
        &self,
        agent: &AgentId,
        run: &str,
        through: u64,
    ) -> anyhow::Result<Option<RunRow>> {
        let row = sqlx::query(
            "SELECT r.* FROM trace.run r JOIN trace.feed f USING (feed_id) \
             WHERE f.agent_id = $1 AND r.replay = $2 AND r.replayed_run = $3 \
             AND r.replayed_through = $4 \
             AND r.dropped_at IS NULL ORDER BY f.place DESC, r.run_n DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .bind(ReplayKind::PlayOn.word())
        .bind(run)
        .bind(i64::try_from(through)?)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.as_ref().map(run_of))
    }

    /// **Whether the agent's newest run says that its state stopped** (Spec
    /// 6.6), with that run's identity where its `load` was caught. The
    /// agent's next load begins another run, which says nothing of it. A
    /// replay is passed over: it leaves the agent as it was.
    pub async fn state_lost(&self, agent: &AgentId) -> anyhow::Result<Option<Option<String>>> {
        let newest: Option<(bool, Option<String>)> = sqlx::query_as(
            "SELECT r.state_lost IS NOT NULL, r.run_id FROM trace.run r JOIN trace.feed f USING (feed_id) \
             WHERE f.agent_id = $1 AND r.replay IS NULL \
             ORDER BY f.place DESC, r.run_n DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(newest.and_then(|(lost, run)| lost.then_some(run)))
    }

    /// Every feed, for the start's cut back.
    pub async fn every_feed(&self) -> anyhow::Result<Vec<FeedRow>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {FEED_COLUMNS} FROM trace.feed ORDER BY agent_id, place"
        )))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(feed_of).collect())
    }

    /// The feed's runs, by their `run` line.
    pub async fn runs_of_feed(&self, feed_id: &str) -> anyhow::Result<Vec<RunRow>> {
        let rows = sqlx::query("SELECT * FROM trace.run WHERE feed_id = $1 ORDER BY run_n")
            .bind(feed_id)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(run_of).collect())
    }

    /// **How many bytes of a file the catalog names**: a run's by its `run`
    /// line, or the feed's own; 0 where no row names it.
    pub async fn stored_bytes(&self, feed_id: &str, run_n: Option<u64>) -> anyhow::Result<u64> {
        let bytes: Option<i64> = match run_n {
            Some(n) => {
                sqlx::query_scalar(
                    "SELECT file_bytes FROM trace.run WHERE feed_id = $1 AND run_n = $2",
                )
                .bind(feed_id)
                .bind(i64::try_from(n)?)
                .fetch_optional(&self.pool)
                .await?
            }
            None => {
                sqlx::query_scalar("SELECT feed_bytes FROM trace.feed WHERE feed_id = $1")
                    .bind(feed_id)
                    .fetch_optional(&self.pool)
                    .await?
            }
        };
        Ok(u64::try_from(bytes.unwrap_or(0))?)
    }

    /// **One run of the agent's**, by its feed and its `run` line, with
    /// whether its feed is closed; none where the agent holds no such run.
    pub async fn run_on(
        &self,
        agent: &AgentId,
        feed_id: &str,
        run_n: u64,
    ) -> anyhow::Result<Option<(RunRow, bool)>> {
        let row = sqlx::query(
            "SELECT r.*, f.closed_at IS NOT NULL AS feed_closed FROM trace.run r \
             JOIN trace.feed f USING (feed_id) \
             WHERE f.agent_id = $1 AND r.feed_id = $2 AND r.run_n = $3",
        )
        .bind(agent.as_str())
        .bind(feed_id)
        .bind(i64::try_from(run_n)?)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row
            .as_ref()
            .map(|row| (run_of(row), row.get::<bool, _>("feed_closed"))))
    }

    /// The run on line `run_n` of the feed, with its feed's place.
    pub async fn run_placed(
        &self,
        agent: &AgentId,
        feed_id: &str,
        run_n: u64,
    ) -> anyhow::Result<Option<(i32, RunRow)>> {
        let row = sqlx::query(
            "SELECT r.*, f.place FROM trace.run r JOIN trace.feed f USING (feed_id) \
             WHERE f.agent_id = $1 AND f.feed_id = $2 AND r.run_n = $3",
        )
        .bind(agent.as_str())
        .bind(feed_id)
        .bind(i64::try_from(run_n)?)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| (row.get("place"), run_of(&row))))
    }

    /// **Whether nothing began since a person was told** what goes with the
    /// traces that they let go (Spec 7.13), read in the transaction that drops
    /// them: what is recorded after that read came after the drop.
    pub(super) async fn still_as_told(
        tx: &mut sqlx::PgConnection,
        agent: &AgentId,
        told: Option<&Looked>,
    ) -> anyhow::Result<bool> {
        let Some(told) = told else {
            return Ok(true);
        };
        let now: Vec<(i32, i64, i64)> = sqlx::query_as(
            "SELECT f.place, r.run_n, r.last_n FROM trace.run r JOIN trace.feed f USING (feed_id) \
             WHERE f.agent_id = $1 AND r.dropped_at IS NULL AND r.replay IS NULL \
             AND (f.place, r.run_n) > ($2::integer, $3::bigint)",
        )
        .bind(agent.as_str())
        .bind(told.after.0)
        .bind(i64::try_from(told.after.1)?)
        .fetch_all(&mut *tx)
        .await?;
        Ok(now.iter().all(|(place, run_n, last_n)| {
            let known = told.runs.get(&(*place, *run_n as u64));
            known.is_some_and(|last| last.is_none_or(|last| last == *last_n as u64))
        }))
    }

    /// **A person's drop of a run's trace, in the catalog** (Spec 7.11),
    /// its first record `first` written already by the caller and run by
    /// the catch's writer for the agent, so no file being written is
    /// removed: under the identity exclusion held shared, the session and
    /// the `operator` grant checked again; the run's row read locked and
    /// refused where it is dropped already, or where its `end` was not
    /// caught and its feed is open ([`RunRow::droppable`]); the row marked
    /// with who, when and the record; where the feed is closed and no run
    /// of it is then left undropped, the feed's own file taken with it
    /// ([`Store::take_own_file`]); and the outcome committed with it. An
    /// open feed keeps its own file whole until it closes. The files are
    /// removed after the commit, the caller's: at the next start a run's
    /// file a drop left is named by no row and removed unread, and a closed
    /// feed's own file is named at length 0 and cut.
    pub async fn drop_run(&self, agent: &AgentId, asked: &Dropping) -> anyhow::Result<Dropped> {
        let Dropping {
            feed_id,
            run_n,
            session_id,
            person,
            first,
            told,
        } = asked;
        let (session_id, run_n) = (*session_id, *run_n);
        let mut tx = super::access::shared_hold(self).await?;
        let operator: bool = if super::identity::session_stands(&mut tx, session_id, person).await?
        {
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM role_grant WHERE person_id = $1 \
                     AND agent_id = $2 AND role = 'operator' AND revoked_at IS NULL)",
            )
            .bind(person)
            .bind(agent.as_str())
            .fetch_one(&mut *tx)
            .await?
        } else {
            false
        };
        if !operator {
            tx.rollback().await?;
            return Ok(Dropped::AuthorityGone);
        }
        let feed = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {FEED_COLUMNS} FROM trace.feed WHERE feed_id = $1 AND agent_id = $2 FOR UPDATE"
        )))
        .bind(feed_id)
        .bind(agent.as_str())
        .fetch_optional(&mut *tx)
        .await?
        .as_ref()
        .map(feed_of);
        let run =
            sqlx::query("SELECT * FROM trace.run WHERE feed_id = $1 AND run_n = $2 FOR UPDATE")
                .bind(feed_id)
                .bind(i64::try_from(run_n)?)
                .fetch_optional(&mut *tx)
                .await?
                .as_ref()
                .map(run_of);
        let (Some(feed), Some(run)) = (feed, run) else {
            anyhow::bail!("run {run_n} of feed {feed_id} is not in the catalog");
        };
        if run.dropped.is_some() {
            tx.rollback().await?;
            return Ok(Dropped::Already);
        }
        // Its pack's first step locks this row too, so one of the two sees
        // the other.
        let making: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM trace.pack_run r JOIN trace.pack p USING (pack_id) \
             WHERE r.feed_id = $1 AND r.run_n = $2 AND p.state = 'making')",
        )
        .bind(feed_id)
        .bind(run_n as i64)
        .fetch_one(&mut *tx)
        .await?;
        if making || run.packed.is_some() {
            tx.rollback().await?;
            return Ok(Dropped::InPack);
        }
        if !run.droppable(feed.closed) {
            tx.rollback().await?;
            return Ok(Dropped::NotClosed);
        }
        if !Self::still_as_told(&mut tx, agent, told.as_ref()).await? {
            tx.rollback().await?;
            return Ok(Dropped::Changed);
        }
        sqlx::query(
            "UPDATE trace.run SET dropped_by = $3, dropped_at = clock_timestamp(), \
             dropped_record = $4 WHERE feed_id = $1 AND run_n = $2",
        )
        .bind(feed_id)
        .bind(run_n as i64)
        .bind(person)
        .bind(first)
        .execute(&mut *tx)
        .await?;
        let own = if feed.closed {
            Self::take_own_file(&mut tx, feed_id).await?
        } else {
            None
        };
        super::commit::commit_with_outcome(tx, "trace drop", self, first).await?;
        Ok(Dropped::Done { own })
    }

    /// **A closed feed's own file taken with its last run** (Spec 7.11),
    /// inside the transaction of the drop or of the close that makes it so:
    /// where the feed holds a run and every run of it is dropped, the feed
    /// names its last line, that line's hash and its body's name, and its
    /// own file's length is 0. Answers that last line where it took it.
    pub(super) async fn take_own_file(
        tx: &mut sqlx::PgConnection,
        feed_id: &str,
    ) -> anyhow::Result<Option<u64>> {
        let taken: Option<i64> = sqlx::query_scalar(
            "UPDATE trace.feed SET own_dropped_n = last_n, own_dropped_hash = last_hash, \
             own_dropped_body = coalesce(last_body, 'line'), feed_bytes = 0 \
             WHERE feed_id = $1 AND last_n >= 1 AND own_dropped_n IS NULL \
             AND EXISTS (SELECT 1 FROM trace.run WHERE feed_id = $1) \
             AND NOT EXISTS (SELECT 1 FROM trace.run WHERE feed_id = $1 AND dropped_at IS NULL) \
             RETURNING last_n",
        )
        .bind(feed_id)
        .fetch_optional(&mut *tx)
        .await?;
        Ok(taken.map(|n| n as u64))
    }

    /// The feed's breaks, in the order kept.
    pub async fn breaks_of_feed(&self, feed_id: &str) -> anyhow::Result<Vec<BreakRow>> {
        let rows = sqlx::query(
            "SELECT n, kind, said, bytes, sha256 FROM trace.break WHERE feed_id = $1 \
             ORDER BY break_id",
        )
        .bind(feed_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(break_of).collect())
    }

    /// The first `load` answered on the agent after `after`, by its audit.
    async fn load_answered_after(
        tx: &mut sqlx::PgConnection,
        agent: &str,
        after: DateTime<Utc>,
    ) -> anyhow::Result<Option<DateTime<Utc>>> {
        Ok(sqlx::query_scalar(
            "SELECT at FROM audit WHERE target_kind = 'agent' AND target_id = $1 \
             AND action = 'load' AND outcome IS NOT NULL AND at > $2 ORDER BY at LIMIT 1",
        )
        .bind(agent)
        .bind(after)
        .fetch_optional(&mut *tx)
        .await?)
    }

    /// **A new feed, in its place** (Spec 7.11): the agent's latest feed,
    /// if any, is closed, its runs with no `end` caught closed with it, and
    /// the new feed takes the next place, joined to it with what was seen.
    /// One transaction, the agent's feeds locked. Answers the new row and
    /// the `run` line of each run it closed with no `end` caught, with
    /// whether its `run` line was caught: a run past the feed's last line,
    /// left by a feed set back, had none of its lines caught. Where every
    /// run of the feed it closes is dropped already, the close takes that
    /// feed's own file ([`Store::take_own_file`]), and the answer names the
    /// feed whose own file is to be removed: the one closed, or on an
    /// opening answered again, the one before it where its own file was
    /// taken.
    pub async fn open_feed(
        &self,
        feed_id: &str,
        agent: &AgentId,
        instance: &str,
    ) -> anyhow::Result<(FeedRow, Vec<(u64, bool)>, Option<String>)> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT 1 FROM agent WHERE agent_id = $1 FOR UPDATE")
            .bind(agent.as_str())
            .execute(&mut *tx)
            .await?;
        let before = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {FEED_COLUMNS} FROM trace.feed WHERE agent_id = $1 \
             ORDER BY place DESC LIMIT 1"
        )))
        .bind(agent.as_str())
        .fetch_optional(&mut *tx)
        .await?
        .as_ref()
        .map(feed_of);
        // **An opening already committed is answered again** (Spec 7.11):
        // where its commit's answer was lost, the writer tries again and
        // finds its own feed the latest. It is that feed, never a second
        // one, with the runs its opening closed.
        if let Some(b) = before.as_ref().filter(|b| b.feed_id == feed_id) {
            if b.instance != instance {
                anyhow::bail!(
                    "feed {feed_id} is of instance {}, not {instance}",
                    b.instance
                );
            }
            let closed = sqlx::query_as::<_, (i64, bool)>(
                "SELECT r.run_n, r.run_n <= f.last_n FROM trace.run r \
                 JOIN trace.feed f ON f.feed_id = r.feed_id \
                 WHERE r.feed_id = (SELECT before_feed FROM trace.feed WHERE feed_id = $1) \
                 AND r.closed AND r.end_reason IS NULL ORDER BY r.run_n",
            )
            .bind(feed_id)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|(n, caught)| (n as u64, caught))
            .collect();
            let own: Option<String> = sqlx::query_scalar(
                "SELECT feed_id FROM trace.feed WHERE feed_id = \
                 (SELECT before_feed FROM trace.feed WHERE feed_id = $1) \
                 AND own_dropped_n IS NOT NULL",
            )
            .bind(feed_id)
            .fetch_optional(&mut *tx)
            .await?;
            tx.commit().await?;
            return Ok((b.clone(), closed, own));
        }
        let mut closed = Vec::new();
        let mut own = None;
        let (place, joined, before_id, before_n, before_hash) = match &before {
            None => (1, None, None, None, None),
            Some(b) => {
                let after_idle = match b.last_idle_at {
                    Some(at) => Self::load_answered_after(&mut tx, agent.as_str(), at).await?,
                    None => None,
                };
                let after_last = Self::load_answered_after(
                    &mut tx,
                    agent.as_str(),
                    b.last_at.unwrap_or(b.began_at),
                )
                .await?;
                sqlx::query(
                    "UPDATE trace.feed SET closed_at = clock_timestamp() \
                     WHERE feed_id = $1 AND closed_at IS NULL",
                )
                .bind(&b.feed_id)
                .execute(&mut *tx)
                .await?;
                closed = sqlx::query_scalar::<_, i64>(
                    "UPDATE trace.run SET closed = true \
                     WHERE feed_id = $1 AND end_reason IS NULL AND NOT closed RETURNING run_n",
                )
                .bind(&b.feed_id)
                .fetch_all(&mut *tx)
                .await?
                .into_iter()
                .map(|n| (n as u64, n as u64 <= b.last_n))
                .collect();
                closed.sort_unstable();
                if Self::take_own_file(&mut tx, &b.feed_id).await?.is_some() {
                    own = Some(b.feed_id.clone());
                }
                (
                    b.place + 1,
                    Some(join_said(b, after_idle, after_last)),
                    Some(b.feed_id.clone()),
                    Some(b.last_n as i64),
                    b.last_hash.clone(),
                )
            }
        };
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO trace.feed (feed_id, agent_id, instance, place, before_feed, \
             before_last_n, before_last_hash, joined) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
             RETURNING {FEED_COLUMNS}"
        )))
        .bind(feed_id)
        .bind(agent.as_str())
        .bind(instance)
        .bind(place)
        .bind(before_id)
        .bind(before_n)
        .bind(before_hash)
        .bind(joined)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok((feed_of(&row), closed, own))
    }

    /// **Breaks found at the server's start** (Spec 7.11), kept as one
    /// commit's are, once each.
    /// Answers how many it added: a break already kept is not added again.
    pub async fn keep_breaks(&self, feed_id: &str, breaks: &[BreakRow]) -> anyhow::Result<u64> {
        let mut tx = self.pool.begin().await?;
        let mut added = 0;
        for b in breaks {
            added += sqlx::query(
                "INSERT INTO trace.break (feed_id, n, kind, said, bytes, sha256) \
                 VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
            )
            .bind(feed_id)
            .bind(b.n as i64)
            .bind(b.kind)
            .bind(&b.said)
            .bind(b.bytes.map(|v| v as i64))
            .bind(&b.sha256)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        }
        tx.commit().await?;
        Ok(added)
    }

    /// **A feed set back to what its files hold** (Spec 7.11): a commit
    /// whose answer was lost left the files cut back and the catalog ahead
    /// of them, and none of the lines past what they hold was acknowledged,
    /// so the service holds them and carries them again. In one
    /// transaction: the feed's last line (`last`: its number, hash and
    /// body's name, none where the files hold no line), the feed file's
    /// length, and each run's row as the files hold it.
    pub async fn rewind_feed(
        &self,
        feed_id: &str,
        last: Option<(u64, String, String)>,
        feed_bytes: u64,
        runs: &[RunRow],
    ) -> anyhow::Result<()> {
        let mut tx = self.pool.begin().await?;
        let (n, hash, body) = match last {
            Some((n, hash, body)) => (n, Some(hash), Some(body)),
            None => (0, None, None),
        };
        sqlx::query(
            "UPDATE trace.feed SET last_n = $2, last_hash = $3, last_body = $4, \
             feed_bytes = $5 WHERE feed_id = $1",
        )
        .bind(feed_id)
        .bind(n as i64)
        .bind(hash)
        .bind(body)
        .bind(feed_bytes as i64)
        .execute(&mut *tx)
        .await?;
        for run in runs {
            sqlx::query(
                "UPDATE trace.run SET last_n = $3, end_reason = $4, end_hash = $5, \
                 file_bytes = $6, closed = $7, \
                 follows = CASE WHEN (last_n, file_bytes) = ($3, $6) THEN follows END, \
                 state_lost = CASE WHEN state_lost <= $3 THEN state_lost END, \
                 load_line = CASE WHEN load_line <= $3 THEN load_line END, \
                 from_save_point = CASE WHEN load_line <= $3 THEN from_save_point END, \
                 reset_run = CASE WHEN load_line <= $3 THEN reset_run END, \
                 reset_reason = CASE WHEN load_line <= $3 THEN reset_reason END, \
                 changes_run = CASE WHEN load_line <= $3 THEN changes_run END, \
                 changes_count = CASE WHEN load_line <= $3 THEN changes_count END, \
                 changes_sequence = CASE WHEN load_line <= $3 THEN changes_sequence END, \
                 facts_read = facts_read AND coalesce(last_save_point_line <= $3, true), \
                 last_save_point = CASE WHEN last_save_point_line <= $3 THEN last_save_point END, \
                 last_save_point_line = \
                 CASE WHEN last_save_point_line <= $3 THEN last_save_point_line END, \
                 unload_line = CASE WHEN unload_line <= $3 THEN unload_line END, \
                 unload_at = CASE WHEN unload_line <= $3 THEN unload_at END \
                 WHERE feed_id = $1 AND run_n = $2",
            )
            .bind(feed_id)
            .bind(run.run_n as i64)
            .bind(run.last_n as i64)
            .bind(&run.end_reason)
            .bind(&run.end_hash)
            .bind(run.file_bytes as i64)
            .bind(run.closed)
            .execute(&mut *tx)
            .await?;
        }
        unsay_points(&mut tx, feed_id).await?;
        tx.commit().await?;
        Ok(())
    }

    /// **The runs to read** (Spec 7.13), oldest first: loose, not
    /// dropped and [`FINISHED`], and unread, or of which nobody knows whether
    /// their lines follow ([`FOLLOWS`]).
    pub async fn unread_runs(&self) -> anyhow::Result<Vec<UnreadRun>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT f.agent_id, r.feed_id, r.run_n, r.last_n, r.file_bytes, r.first_prev, \
                 coalesce(r.end_hash, {LAST_HASH}) AS last_hash, \
                 ARRAY(SELECT b.n FROM trace.break b WHERE b.feed_id = r.feed_id \
                 AND b.n BETWEEN r.run_n AND r.last_n AND b.kind IN ('skipped', 'gone')) AS holes \
                 FROM trace.run r JOIN trace.feed f USING (feed_id) \
                 WHERE (NOT r.facts_read OR {FOLLOWS} IS NULL) \
                 AND r.dropped_at IS NULL AND r.pack_id IS NULL AND {FINISHED} \
                 ORDER BY f.began_at, f.agent_id, f.place, r.run_n"
        )))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| UnreadRun {
                agent_id: r.get("agent_id"),
                feed_id: r.get("feed_id"),
                run_n: r.get::<i64, _>("run_n") as u64,
                last_n: r.get::<i64, _>("last_n") as u64,
                file_bytes: r.get::<i64, _>("file_bytes") as u64,
                first_prev: r.get("first_prev"),
                last_hash: r.get("last_hash"),
                holes: r
                    .get::<Vec<i64>, _>("holes")
                    .into_iter()
                    .map(|n| n as u64)
                    .collect(),
            })
            .collect())
    }

    /// **What a run's whole file says** (Spec 7.13), in place of what its
    /// row said, with the list and whether its lines follow, in one
    /// transaction; nothing where the row is no longer the one read. Answers
    /// whether it was written.
    pub async fn keep_read(
        &self,
        run: &UnreadRun,
        facts: &RunFacts,
        points: &[Point],
        follows: bool,
    ) -> anyhow::Result<bool> {
        let mut tx = self.pool.begin().await?;
        let update = format!(
            "UPDATE trace.run SET ({FACT_COLUMNS}, facts_read, follows) = \
             ($5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, true, $19) \
             WHERE feed_id = $1 AND run_n = $2 AND last_n = $3 AND file_bytes = $4 \
             AND dropped_at IS NULL AND pack_id IS NULL AND (NOT facts_read OR follows IS NULL)"
        );
        let query = sqlx::query(sqlx::AssertSqlSafe(update))
            .bind(&run.feed_id)
            .bind(run.run_n as i64)
            .bind(run.last_n as i64)
            .bind(run.file_bytes as i64);
        if bind_facts(query, facts)
            .bind(follows)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 0
        {
            tx.rollback().await?;
            return Ok(false);
        }
        for point in points {
            keep_point(&mut tx, &run.feed_id, run.run_n, point).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    /// **One commit of the catch** (Spec 7.11): in one transaction, the
    /// feed's last line written and synced, its file's length, the runs it
    /// touched and its breaks. Once it is committed the lines it names are
    /// stored, and the server acknowledges them.
    pub async fn commit_catch(&self, feed_id: &str, commit: &Commit) -> anyhow::Result<()> {
        let mut tx = self.pool.begin().await?;
        if let Some((n, hash, body, at)) = &commit.last {
            sqlx::query(
                "UPDATE trace.feed SET last_n = $2, last_hash = $3, last_body = $4, last_at = $5 \
                 WHERE feed_id = $1",
            )
            .bind(feed_id)
            .bind(*n as i64)
            .bind(hash)
            .bind(body)
            .bind(at)
            .execute(&mut *tx)
            .await?;
        }
        if let Some(bytes) = commit.feed_bytes {
            sqlx::query("UPDATE trace.feed SET feed_bytes = $2 WHERE feed_id = $1")
                .bind(feed_id)
                .bind(bytes as i64)
                .execute(&mut *tx)
                .await?;
        }
        if let Some((next, at)) = commit.idle {
            sqlx::query(
                "UPDATE trace.feed SET last_idle_next = $2, last_idle_at = $3 WHERE feed_id = $1",
            )
            .bind(feed_id)
            .bind(next as i64)
            .bind(at)
            .execute(&mut *tx)
            .await?;
        }
        for run in &commit.runs {
            // **A new run's row is read**: the catch takes each of its
            // lines. A row that stood unread stays so. **One that says more
            // than this commit knows is unread again**: a commit that landed
            // though its answer was lost is made again, and the reader may
            // have filled the row between the two.
            let insert = format!(
                "INSERT INTO trace.run AS r (feed_id, run_n, buffer, on_full, started, run_id, \
                 first_prev, last_n, end_reason, end_hash, closed, file_bytes, state_lost, \
                 {FACT_COLUMNS}, facts_read) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, \
                 $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, true) \
                 ON CONFLICT (feed_id, run_n) DO UPDATE SET run_id = EXCLUDED.run_id, \
                 last_n = EXCLUDED.last_n, end_reason = EXCLUDED.end_reason, \
                 end_hash = EXCLUDED.end_hash, closed = EXCLUDED.closed, \
                 file_bytes = EXCLUDED.file_bytes, state_lost = EXCLUDED.state_lost, \
                 ({FACT_COLUMNS}) = (EXCLUDED.load_line, EXCLUDED.from_save_point, \
                 EXCLUDED.reset_run, EXCLUDED.reset_reason, EXCLUDED.changes_run, \
                 EXCLUDED.changes_count, EXCLUDED.changes_sequence, EXCLUDED.last_save_point, \
                 EXCLUDED.last_save_point_line, EXCLUDED.unload_line, EXCLUDED.unload_at, \
                 EXCLUDED.replay, EXCLUDED.replayed_run, EXCLUDED.replayed_through), \
                 follows = CASE WHEN (r.last_n, r.file_bytes) \
                 = (EXCLUDED.last_n, EXCLUDED.file_bytes) THEN r.follows END, \
                 facts_read = r.facts_read \
                 AND (r.load_line IS NULL OR EXCLUDED.load_line IS NOT NULL) \
                 AND (r.last_save_point_line IS NULL \
                 OR EXCLUDED.last_save_point_line IS NOT NULL) \
                 AND (r.unload_line IS NULL OR EXCLUDED.unload_line IS NOT NULL)"
            );
            let query = sqlx::query(sqlx::AssertSqlSafe(insert))
                .bind(&run.feed_id)
                .bind(run.run_n as i64)
                .bind(run.buffer.map(|v| v as i64))
                .bind(&run.on_full)
                .bind(&run.started)
                .bind(&run.run_id)
                .bind(&run.first_prev)
                .bind(run.last_n as i64)
                .bind(&run.end_reason)
                .bind(&run.end_hash)
                .bind(run.closed)
                .bind(run.file_bytes as i64)
                .bind(run.state_lost.map(|v| v as i64));
            bind_facts(query, &run.facts).execute(&mut *tx).await?;
        }
        for (run_n, point) in &commit.points {
            keep_point(&mut tx, feed_id, *run_n, point).await?;
        }
        for b in &commit.breaks {
            sqlx::query(
                "INSERT INTO trace.break (feed_id, n, kind, said, bytes, sha256) \
                 VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
            )
            .bind(feed_id)
            .bind(b.n as i64)
            .bind(b.kind)
            .bind(&b.said)
            .bind(b.bytes.map(|v| v as i64))
            .bind(&b.sha256)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
