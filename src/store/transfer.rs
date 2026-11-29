//! **The transfers' rows** (Spec 6.2, 8.3, migration `0039`): one row per
//! transfer Confirm asked and one per path of its plan, the record of what
//! the box reported. The ticket never enters the store.
//!
//! A transfer is begun `running` by Confirm's post, after its first record,
//! and ended once: `done` or `failed` by admin-con's end as the listener
//! lands it, or `ended` by its connection's end, its bound or a server
//! restart. These writes are the server's, about a transfer an audited post
//! began, and carry no audit record of their own.

use chrono::{DateTime, Utc};
use sqlx::{Postgres, Row, Transaction};

use crate::link::frames::{TransferFile, transfer_result};
use crate::store::Store;

/// One transfer's row and its file rows.
#[derive(Debug, Clone)]
pub struct Transfer {
    pub transfer_id: String,
    pub setup_id: String,
    pub asked_by: String,
    pub asked_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    /// `running`, `done`, `failed` or `ended`.
    pub state: String,
    pub reason: Option<String>,
    pub files: Vec<TransferFile>,
}

/// **A transfer already runs for the setup** (Spec 6.2, step 5).
#[derive(Debug, PartialEq, Eq)]
pub struct AlreadyRunning;

/// **How a transfer landed**: its state and reason as the store holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landed {
    pub state: String,
    pub reason: Option<String>,
}

/// The most paths one transfer's end may carry: a plan holds a decoder's
/// parts and an adapter's file, far fewer.
pub const TRANSFER_FILES_BOUND: usize = 1024;

/// **The outcome a box's end lands as** (Spec 8.3): `done` only where the
/// box said `done`, named at least one path, and every path is `found` or
/// `pulled`; anything else is `failed` with a reason.
fn judged(outcome: &str, reason: Option<String>, files: &[TransferFile]) -> Landed {
    let every_right = !files.is_empty()
        && files
            .iter()
            .all(|f| f.result == transfer_result::FOUND || f.result == transfer_result::PULLED);
    if outcome == "done" && every_right {
        return Landed {
            state: "done".to_owned(),
            reason: None,
        };
    }
    let reason = reason.filter(|r| !r.is_empty()).unwrap_or_else(|| {
        if outcome == "done" {
            "the box said done but named a path not on the disk".to_owned()
        } else {
            match files.iter().find(|f| f.result == transfer_result::FAILED) {
                Some(f) => format!("{} failed", f.path),
                None => "the box said the transfer failed".to_owned(),
            }
        }
    });
    Landed {
        state: "failed".to_owned(),
        reason: Some(reason),
    }
}

impl Store {
    /// **A transfer begun `running`** inside the caller's transaction:
    /// refused where one already runs for the setup.
    pub async fn begin_transfer_in(
        tx: &mut Transaction<'_, Postgres>,
        transfer_id: &str,
        setup_id: &str,
        person: &str,
    ) -> anyhow::Result<Result<(), AlreadyRunning>> {
        let inserted = sqlx::query(
            "INSERT INTO setup_transfer (transfer_id, setup_id, asked_by, state) \
             VALUES ($1, $2, $3, 'running') \
             ON CONFLICT (setup_id) WHERE state = 'running' DO NOTHING",
        )
        .bind(transfer_id)
        .bind(setup_id)
        .bind(person)
        .execute(&mut **tx)
        .await?;
        Ok(if inserted.rows_affected() == 1 {
            Ok(())
        } else {
            Err(AlreadyRunning)
        })
    }

    /// **A transfer begun** in a transaction of its own.
    pub async fn begin_transfer(
        &self,
        transfer_id: &str,
        setup_id: &str,
        person: &str,
    ) -> anyhow::Result<Result<(), AlreadyRunning>> {
        let mut tx = self.pool.begin().await?;
        let begun = Self::begin_transfer_in(&mut tx, transfer_id, setup_id, person).await?;
        tx.commit().await?;
        Ok(begun)
    }

    /// **admin-con's end landed** (Spec 8.3): the row ended `done` or
    /// `failed` as [`judged`] decides, and one row per path, in one
    /// transaction, where the transfer still runs. A report the store
    /// refuses (a path or blob of no shape, a path named twice, more than
    /// [`TRANSFER_FILES_BOUND`]) lands the row `failed`, saying so, with no
    /// file rows. `None` where the transfer had already ended.
    pub async fn land_transfer(
        &self,
        transfer_id: &str,
        outcome: &str,
        reason: Option<String>,
        files: &[TransferFile],
    ) -> anyhow::Result<Option<Landed>> {
        let landed = judged(outcome, reason, files);
        if files.len() <= TRANSFER_FILES_BOUND {
            match self.land_with_files(transfer_id, &landed, files).await {
                Ok(done) => return Ok(done.then_some(landed)),
                Err(e) => {
                    tracing::warn!("transfer {transfer_id}: the box's report was refused: {e:#}");
                }
            }
        }
        let refused = Landed {
            state: "failed".to_owned(),
            reason: Some("the box's report could not be recorded".to_owned()),
        };
        let mut tx = self.pool.begin().await?;
        let ended = end_row(&mut tx, transfer_id, &refused).await?;
        tx.commit().await?;
        Ok(ended.then_some(refused))
    }

    async fn land_with_files(
        &self,
        transfer_id: &str,
        landed: &Landed,
        files: &[TransferFile],
    ) -> anyhow::Result<bool> {
        let mut tx = self.pool.begin().await?;
        if !end_row(&mut tx, transfer_id, landed).await? {
            return Ok(false);
        }
        for file in files {
            let bytes = i64::try_from(file.bytes)?;
            let reason = if file.result == transfer_result::FAILED {
                Some(
                    file.reason
                        .clone()
                        .unwrap_or_else(|| "no reason given".to_owned()),
                )
            } else {
                None
            };
            sqlx::query(
                "INSERT INTO setup_transfer_file \
                 (transfer_id, path, blob, bytes, sha256, result, reason) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(transfer_id)
            .bind(&file.path)
            .bind(&file.blob)
            .bind(bytes)
            .bind(&file.sha256)
            .bind(&file.result)
            .bind(reason)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    /// **A running transfer ended** `ended`, with why: its connection
    /// ended, its bound passed, or its end could not be landed. False where
    /// it had already ended.
    pub async fn end_transfer(&self, transfer_id: &str, why: &str) -> anyhow::Result<bool> {
        let mut tx = self.pool.begin().await?;
        let ended = end_row(
            &mut tx,
            transfer_id,
            &Landed {
                state: "ended".to_owned(),
                reason: Some(why.to_owned()),
            },
        )
        .await?;
        tx.commit().await?;
        Ok(ended)
    }

    /// **Every running transfer ended at the listener's start** (Spec 6.2,
    /// step 5): no ticket outlives the process that held it.
    pub async fn end_running_transfers(&self) -> anyhow::Result<u64> {
        Ok(sqlx::query(
            "UPDATE setup_transfer SET state = 'ended', finished_at = now(), \
             reason = 'the console restarted during the transfer' WHERE state = 'running'",
        )
        .execute(&self.pool)
        .await?
        .rows_affected())
    }

    /// **The agent's admin credential's fingerprint**, which Confirm
    /// describes the plan for, as the box's own ask would be described.
    pub async fn admin_fingerprint(
        &self,
        agent: &crate::store::AgentId,
    ) -> anyhow::Result<Option<String>> {
        Ok(
            sqlx::query_scalar("SELECT admin_fingerprint FROM agent WHERE agent_id = $1")
                .bind(agent.as_str())
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    /// **A transfer's state and reason** as the store holds them.
    pub async fn transfer_state(&self, transfer_id: &str) -> anyhow::Result<Option<Landed>> {
        Ok(
            sqlx::query("SELECT state, reason FROM setup_transfer WHERE transfer_id = $1")
                .bind(transfer_id)
                .fetch_optional(&self.pool)
                .await?
                .map(|row| Landed {
                    state: row.get("state"),
                    reason: row.get("reason"),
                }),
        )
    }

    /// **The setup's latest transfer** with its file rows, by path.
    pub async fn transfer_of(&self, setup_id: &str) -> anyhow::Result<Option<Transfer>> {
        let Some(row) = sqlx::query(
            "SELECT transfer_id, setup_id, asked_by, asked_at, finished_at, state, reason \
             FROM setup_transfer WHERE setup_id = $1 \
             ORDER BY asked_at DESC, transfer_id DESC LIMIT 1",
        )
        .bind(setup_id)
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        let transfer_id: String = row.get("transfer_id");
        let files = sqlx::query(
            "SELECT path, blob, bytes, sha256, result, reason FROM setup_transfer_file \
             WHERE transfer_id = $1 ORDER BY path",
        )
        .bind(&transfer_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|f| TransferFile {
            path: f.get("path"),
            blob: f.get("blob"),
            bytes: u64::try_from(f.get::<i64, _>("bytes")).unwrap_or(0),
            sha256: f.get("sha256"),
            result: f.get("result"),
            reason: f.get("reason"),
        })
        .collect();
        Ok(Some(Transfer {
            transfer_id,
            setup_id: row.get("setup_id"),
            asked_by: row.get("asked_by"),
            asked_at: row.get("asked_at"),
            finished_at: row.get("finished_at"),
            state: row.get("state"),
            reason: row.get("reason"),
            files,
        }))
    }
}

/// The row ended as `landed` where it still runs.
async fn end_row(
    tx: &mut Transaction<'_, Postgres>,
    transfer_id: &str,
    landed: &Landed,
) -> anyhow::Result<bool> {
    Ok(sqlx::query(
        "UPDATE setup_transfer SET state = $2, reason = $3, finished_at = now() \
         WHERE transfer_id = $1 AND state = 'running'",
    )
    .bind(transfer_id)
    .bind(&landed.state)
    .bind(&landed.reason)
    .execute(&mut **tx)
    .await?
    .rows_affected()
        == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, result: &str) -> TransferFile {
        TransferFile {
            path: path.to_owned(),
            blob: "a".repeat(64),
            bytes: 1,
            sha256: None,
            result: result.to_owned(),
            reason: None,
        }
    }

    /// **`done` lands only where every path is on the disk**: a box that
    /// says done over a failed path, or over no path, lands `failed`.
    #[test]
    fn done_lands_only_where_every_path_is_on_the_disk() {
        let right = [file("a", "found"), file("b", "pulled")];
        assert_eq!(judged("done", None, &right).state, "done");
        let one_failed = [file("a", "found"), file("b", "failed")];
        assert_eq!(judged("done", None, &one_failed).state, "failed");
        assert_eq!(judged("done", None, &[]).state, "failed");
        let said = judged("failed", None, &one_failed);
        assert_eq!(said.reason.as_deref(), Some("b failed"));
        let given = judged("failed", Some("no space".to_owned()), &one_failed);
        assert_eq!(given.reason.as_deref(), Some("no space"));
    }
}
