//! **The model pulls' rows** (Spec 2.15, migration `0025`): one row per
//! pull and one per file, the rulings' record of what the console fetched:
//! the repository, the commit, every file's SHA-256 and size, the account
//! that pulled and the time.
//!
//! **An admin's ask is an admin write** (Spec 2.13): the identity exclusion,
//! the session and the admin grant re-checked inside its transaction, and
//! its `ok` outcome committed with it. **A pull is asked `queued`** (migration
//! `0035`; the operator's words of 2026-11-29: a pick made while work runs
//! is acknowledged and queued), **and up to `at_once` run at once**
//! (migration `0037`; the operator's ruling of 2026-11-29): the puller takes
//! a checked queued pull to `running` ([`Store::start_pull`]) only while
//! fewer than `at_once` rows run, counted under [`PULL_SLOTS_LOCK_KEY`], and
//! no index holds the count at the store. An ask is refused only where the
//! queue holds [`QUEUE_BOUND`] pulls. The puller's own writes (taking a pull,
//! progress, a file done, the pull's end) are the server's, about a pull an
//! audited ask began, and carry no audit record of their own.

use chrono::{DateTime, Utc};
use sqlx::{Postgres, Row, Transaction};

use crate::hugging_face::{RepoFile, RepoId};
use crate::store::Store;
use crate::store::admin::{Refusal, authorized};
use crate::store::commit::commit_with_outcome;

/// A pull's row.
#[derive(Debug, Clone)]
pub struct Pull {
    pub pull_id: String,
    pub repository: String,
    pub commit: String,
    pub account: Option<String>,
    /// The name of the person who asked.
    pub asked_by: String,
    pub asked_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub state: String,
    pub reason: Option<String>,
    /// The name of the admin whose cancel ended the pull.
    pub cancelled_by: Option<String>,
    /// Whether its found parts' check stage has ended (migration `0037`).
    pub checked: bool,
    /// Why a checked pull still waits queued, where it waits for space.
    pub waiting_for: Option<String>,
}

/// A file's row.
#[derive(Debug, Clone)]
pub struct PullFile {
    /// The file as asked, its `lfs` flag the listing's at the ask, and its
    /// SHA-256 the console's computed one once verified (#138).
    pub file: RepoFile,
    pub bytes_done: i64,
    /// `downloaded` or `found`, once the file is verified.
    pub source: Option<String>,
    /// Whether the file is to be fetched: its blob missing, or its check
    /// failed (migration `0037`).
    pub fetching: bool,
}

/// Where a file's bytes came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Downloaded,
    Found,
}

impl Source {
    fn as_str(self) -> &'static str {
        match self {
            Source::Downloaded => "downloaded",
            Source::Found => "found",
        }
    }
}

/// **The advisory key the running pulls are counted under** (Spec 2.15),
/// as each take counts them before it writes.
pub const PULL_SLOTS_LOCK_KEY: i64 = i64::from_be_bytes(*b"weaverps");

const PULL: &str = "SELECT m.pull_id, m.repository, m.commit_id, m.account, p.name AS asked_by, \
     m.asked_at, m.finished_at, m.state, m.reason, c.name AS cancelled_by, m.checked, m.waiting_for \
     FROM model_pull m JOIN person p ON p.person_id = m.asked_by \
     LEFT JOIN person c ON c.person_id = m.cancelled_by";

fn pull_of(r: &sqlx::postgres::PgRow) -> Pull {
    Pull {
        pull_id: r.get("pull_id"),
        repository: r.get("repository"),
        commit: r.get("commit_id"),
        account: r.get("account"),
        asked_by: r.get("asked_by"),
        asked_at: r.get("asked_at"),
        finished_at: r.get("finished_at"),
        state: r.get("state"),
        reason: r.get("reason"),
        cancelled_by: r.get("cancelled_by"),
        checked: r.get("checked"),
        waiting_for: r.get("waiting_for"),
    }
}

/// **How many pulls the queue holds**, queued and running together: an ask
/// past them is refused.
pub const QUEUE_BOUND: usize = 8;

/// **A pull's rows in an admin's transaction**: the pull's row, `queued`,
/// and a row for each file, in the order given; the puller takes it when
/// its turn comes. Refused where the queue holds [`QUEUE_BOUND`] pulls. The
/// setup's pick writes its pull through this too, in its own transaction
/// (Spec 6.2).
pub(crate) async fn insert_pull(
    tx: &mut Transaction<'_, Postgres>,
    admin: &str,
    pull_id: &str,
    repo: &RepoId,
    commit: &str,
    account: Option<&str>,
    files: &[RepoFile],
) -> anyhow::Result<Result<(), Refusal>> {
    let held: i64 =
        sqlx::query_scalar("SELECT count(*) FROM model_pull WHERE state IN ('queued', 'running')")
            .fetch_one(&mut **tx)
            .await?;
    if usize::try_from(held).unwrap_or(usize::MAX) >= QUEUE_BOUND {
        return Ok(Err(Refusal::QueueFull(QUEUE_BOUND)));
    }
    sqlx::query(
        "INSERT INTO model_pull (pull_id, repository, commit_id, account, asked_by, state) \
         VALUES ($1, $2, $3, $4, $5, 'queued')",
    )
    .bind(pull_id)
    .bind(repo.to_string())
    .bind(commit)
    .bind(account)
    .bind(admin)
    .execute(&mut **tx)
    .await?;
    for (ordinal, file) in files.iter().enumerate() {
        sqlx::query(
            "INSERT INTO model_pull_file (pull_id, ordinal, path, size, blob_id, sha256, lfs) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(pull_id)
        .bind(ordinal as i32)
        .bind(&file.path)
        .bind(i64::try_from(file.size)?)
        .bind(&file.blob_id)
        .bind(&file.sha256)
        .bind(file.lfs)
        .execute(&mut **tx)
        .await?;
    }
    Ok(Ok(()))
}

impl Store {
    /// **An admin's ask of a pull**: the pull's row, `queued`, and a row
    /// for each file, in the order given. Refused where the queue is full.
    #[allow(clippy::too_many_arguments)]
    pub async fn ask_pull(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        pull_id: &str,
        repo: &RepoId,
        commit: &str,
        account: Option<&str>,
        files: &[RepoFile],
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        if let Err(refusal) =
            insert_pull(&mut tx, admin, pull_id, repo, commit, account, files).await?
        {
            return Ok(Err(refusal));
        }
        commit_with_outcome(tx, "model pull", self, first).await?;
        Ok(Ok(()))
    }

    /// **An admin's cancel of a queued or running pull**: the pull ends
    /// `cancelled`, naming the admin, in the admin's transaction with the
    /// `ok` outcome. Its files' partials stay on disk, so a later pull of
    /// the same files resumes from them. Refused where the pull has ended.
    pub async fn cancel_pull(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        pull_id: &str,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        let written = sqlx::query(
            "UPDATE model_pull SET state = 'cancelled', finished_at = now(), cancelled_by = $2, \
             waiting_for = NULL WHERE pull_id = $1 AND state IN ('queued', 'running')",
        )
        .bind(pull_id)
        .bind(admin)
        .execute(&mut *tx)
        .await?;
        if written.rows_affected() != 1 {
            return Ok(Err(Refusal::PullNotRunning(pull_id.to_owned())));
        }
        commit_with_outcome(tx, "model pull cancel", self, first).await?;
        Ok(Ok(()))
    }

    /// **Every running pull**, the oldest first: each holds a download
    /// slot.
    pub async fn running_pulls(&self) -> anyhow::Result<Vec<Pull>> {
        let query = format!("{PULL} WHERE m.state = 'running' ORDER BY m.asked_at, m.pull_id");
        Ok(sqlx::query(sqlx::AssertSqlSafe(query))
            .fetch_all(&self.pool)
            .await?
            .iter()
            .map(pull_of)
            .collect())
    }

    /// **The queued pulls whose check stage has not ended**, the oldest
    /// first.
    pub async fn unchecked_pulls(&self) -> anyhow::Result<Vec<Pull>> {
        let query = format!(
            "{PULL} WHERE m.state = 'queued' AND NOT m.checked ORDER BY m.asked_at, m.pull_id"
        );
        Ok(sqlx::query(sqlx::AssertSqlSafe(query))
            .fetch_all(&self.pool)
            .await?
            .iter()
            .map(pull_of)
            .collect())
    }

    /// **The queued pulls whose check stage has ended**, the oldest first,
    /// each to take a download slot unless it waits.
    pub async fn checked_pulls(&self) -> anyhow::Result<Vec<Pull>> {
        let query =
            format!("{PULL} WHERE m.state = 'queued' AND m.checked ORDER BY m.asked_at, m.pull_id");
        Ok(sqlx::query(sqlx::AssertSqlSafe(query))
            .fetch_all(&self.pool)
            .await?
            .iter()
            .map(pull_of)
            .collect())
    }

    /// **A pull's check stage ended**, where it still waits queued.
    pub async fn pull_checked(&self, pull_id: &str) -> anyhow::Result<()> {
        sqlx::query("UPDATE model_pull SET checked = true WHERE pull_id = $1 AND state = 'queued'")
            .bind(pull_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// **Why a checked pull waits**, or that it no longer does, where it
    /// still waits queued.
    pub async fn pull_waits(&self, pull_id: &str, why: Option<&str>) -> anyhow::Result<()> {
        sqlx::query(
            "UPDATE model_pull SET waiting_for = $2 WHERE pull_id = $1 AND state = 'queued'",
        )
        .bind(pull_id)
        .bind(why)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **A queued, checked pull taken to `running`**, where fewer than
    /// `at_once` run (Spec 2.15): counted and written under one advisory
    /// lock, so two takes never pass the bound, and taken only where the
    /// row is still queued, so a cancel that lands first is never undone.
    /// Whether it was taken.
    pub async fn start_pull(&self, pull_id: &str, at_once: usize) -> anyhow::Result<bool> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(PULL_SLOTS_LOCK_KEY)
            .execute(&mut *tx)
            .await?;
        let running: i64 =
            sqlx::query_scalar("SELECT count(*) FROM model_pull WHERE state = 'running'")
                .fetch_one(&mut *tx)
                .await?;
        if running >= i64::try_from(at_once)? {
            return Ok(false);
        }
        let taken = sqlx::query(
            "UPDATE model_pull SET state = 'running', waiting_for = NULL \
             WHERE pull_id = $1 AND state = 'queued' AND checked",
        )
        .bind(pull_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(taken.rows_affected() == 1)
    }

    /// **A file to be fetched**: its blob missing, or its check failed.
    pub async fn pull_file_fetching(&self, pull_id: &str, path: &str) -> anyhow::Result<()> {
        sqlx::query(
            "UPDATE model_pull_file SET fetching = true \
             WHERE pull_id = $1 AND path = $2 AND source IS NULL",
        )
        .bind(pull_id)
        .bind(path)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **How many pulls download now**, the rows that run.
    pub async fn pulls_running(&self) -> anyhow::Result<i64> {
        Ok(
            sqlx::query_scalar("SELECT count(*) FROM model_pull WHERE state = 'running'")
                .fetch_one(&self.pool)
                .await?,
        )
    }

    /// A pull by its identity.
    pub async fn pull(&self, pull_id: &str) -> anyhow::Result<Option<Pull>> {
        let query = format!("{PULL} WHERE m.pull_id = $1");
        Ok(sqlx::query(sqlx::AssertSqlSafe(query))
            .bind(pull_id)
            .fetch_optional(&self.pool)
            .await?
            .as_ref()
            .map(pull_of))
    }

    /// The latest pulls, newest first.
    pub async fn pulls(&self, limit: i64) -> anyhow::Result<Vec<Pull>> {
        let query = format!("{PULL} ORDER BY m.asked_at DESC, m.pull_id LIMIT $1");
        Ok(sqlx::query(sqlx::AssertSqlSafe(query))
            .bind(limit)
            .fetch_all(&self.pool)
            .await?
            .iter()
            .map(pull_of)
            .collect())
    }

    /// A pull's files, in the order asked.
    pub async fn pull_files(&self, pull_id: &str) -> anyhow::Result<Vec<PullFile>> {
        let rows = sqlx::query(
            "SELECT path, size, blob_id, sha256, lfs, bytes_done, source, fetching FROM model_pull_file \
             WHERE pull_id = $1 ORDER BY ordinal",
        )
        .bind(pull_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|r| {
                Ok(PullFile {
                    file: RepoFile {
                        path: r.get("path"),
                        size: u64::try_from(r.get::<i64, _>("size"))?,
                        blob_id: r.get("blob_id"),
                        sha256: r.get("sha256"),
                        lfs: r.get("lfs"),
                    },
                    bytes_done: r.get("bytes_done"),
                    source: r.get("source"),
                    fetching: r.get("fetching"),
                })
            })
            .collect()
    }

    /// A file's bytes written so far, where its pull is still queued or
    /// running. Whether they were written.
    pub async fn pull_progress(
        &self,
        pull_id: &str,
        path: &str,
        bytes: u64,
    ) -> anyhow::Result<bool> {
        let written = sqlx::query(
            "UPDATE model_pull_file SET bytes_done = $3 \
             WHERE pull_id = $1 AND path = $2 AND source IS NULL AND EXISTS \
             (SELECT 1 FROM model_pull WHERE pull_id = $1 AND state IN ('queued', 'running'))",
        )
        .bind(pull_id)
        .bind(path)
        .bind(i64::try_from(bytes)?)
        .execute(&self.pool)
        .await?;
        Ok(written.rows_affected() == 1)
    }

    /// **A blob's kept check** (migration `0036`): the fingerprint the
    /// check read and the SHA-256 it verified, where one is kept.
    pub async fn blob_check(
        &self,
        repository: &str,
        blob_id: &str,
    ) -> anyhow::Result<Option<(String, String)>> {
        let row = sqlx::query(
            "SELECT fingerprint, sha256 FROM blob_check WHERE repository = $1 AND blob_id = $2",
        )
        .bind(repository)
        .bind(blob_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| (r.get("fingerprint"), r.get("sha256"))))
    }

    /// **A blob's check kept**, replacing an earlier one of the same blob.
    pub async fn keep_blob_check(
        &self,
        repository: &str,
        blob_id: &str,
        fingerprint: &str,
        sha256: &str,
    ) -> anyhow::Result<()> {
        sqlx::query(
            "INSERT INTO blob_check (repository, blob_id, fingerprint, sha256) \
             VALUES ($1, $2, $3, $4) \
             ON CONFLICT (repository, blob_id) DO UPDATE \
             SET fingerprint = EXCLUDED.fingerprint, sha256 = EXCLUDED.sha256, checked_at = now()",
        )
        .bind(repository)
        .bind(blob_id)
        .bind(fingerprint)
        .bind(sha256)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **A file verified**: its SHA-256 recorded (Hugging Face's for an LFS
    /// file, the console's own for a file kept in git) and where its bytes
    /// came from. Written only where the pull is still queued or running, so a
    /// cancelled pull records nothing more.
    pub async fn pull_file_done(
        &self,
        pull_id: &str,
        path: &str,
        sha256: &str,
        source: Source,
    ) -> anyhow::Result<()> {
        sqlx::query(
            "UPDATE model_pull_file SET sha256 = $3, source = $4, bytes_done = size \
             WHERE pull_id = $1 AND path = $2 AND EXISTS \
             (SELECT 1 FROM model_pull WHERE pull_id = $1 AND state IN ('queued', 'running'))",
        )
        .bind(pull_id)
        .bind(path)
        .bind(sha256)
        .bind(source.as_str())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **A pull ended**: `verified`, or `failed` with its reason, from the
    /// queue (a pull whose every part was found takes no download slot) or
    /// from `running`.
    pub async fn pull_finished(&self, pull_id: &str, failed: Option<&str>) -> anyhow::Result<()> {
        sqlx::query(
            "UPDATE model_pull SET finished_at = now(), waiting_for = NULL, \
             state = CASE WHEN $2::text IS NULL THEN 'verified' ELSE 'failed' END, reason = $2 \
             WHERE pull_id = $1 AND state IN ('queued', 'running')",
        )
        .bind(pull_id)
        .bind(failed)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
