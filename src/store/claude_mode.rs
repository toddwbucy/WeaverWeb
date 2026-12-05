//! **Claude Code's mode switch** (Spec 2.16, migration `0054`): app or
//! development, chosen by an admin on IAM's Claude Code page, one
//! append-only row per switch. The newest row is in use, and with none, app,
//! so a fresh install starts in app. `weaver-claude`'s config admits which
//! modes may run (its `modes`), so the switch chooses and the config bounds.
//!
//! Each write takes the identity exclusion, re-checks the admin's session
//! and grant inside its transaction (`admin::authorized`), checks the
//! version the page read, and commits with its `ok` outcome, as every admin
//! write does (Spec 2.13).

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::claude::config::Mode;
use crate::store::Store;
use crate::store::admin::{Refusal, authorized};
use crate::store::commit::commit_with_outcome;

/// The action every switch is audited under.
pub const ACTION: &str = "claude-code mode";

/// **The mode in use**, as a send carries it and the page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeInUse {
    /// The newest row's version, or 0 where none was written: the version a
    /// switch checks it read.
    pub version: i64,
    pub mode: Mode,
    /// Who chose it and when, or none where no switch was written.
    pub set: Option<(String, DateTime<Utc>)>,
}

impl Store {
    /// **The mode in use**: the newest row's, or app where none stands.
    pub async fn claude_mode_in_use(&self) -> anyhow::Result<ModeInUse> {
        let row = sqlx::query(
            "SELECT version, mode, person_id, set_at FROM claude_mode \
             ORDER BY version DESC LIMIT 1",
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(match row {
            None => ModeInUse {
                version: 0,
                mode: Mode::App,
                set: None,
            },
            Some(row) => ModeInUse {
                version: row.get("version"),
                mode: Mode::of(row.get::<String, _>("mode").as_str())
                    .ok_or_else(|| anyhow::anyhow!("a mode the store holds is not known"))?,
                set: Some((row.get("person_id"), row.get("set_at"))),
            },
        })
    }

    /// **A switch of the mode**, after its first record: refused stale where
    /// a switch was written since `read`, and as unchanged where `mode` is
    /// already in use. Answers the version written.
    pub async fn claude_mode_write(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        mode: Mode,
        read: i64,
    ) -> anyhow::Result<Result<i64, Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        let head =
            sqlx::query("SELECT version, mode FROM claude_mode ORDER BY version DESC LIMIT 1")
                .fetch_optional(&mut *tx)
                .await?;
        let (head, in_use): (i64, String) = match head {
            Some(row) => (row.get("version"), row.get("mode")),
            None => (0, Mode::App.word().to_owned()),
        };
        if head != read {
            return Ok(Err(Refusal::Stale));
        }
        if in_use == mode.word() {
            return Ok(Err(Refusal::ModeUnchanged));
        }
        let version = head + 1;
        sqlx::query(
            "INSERT INTO claude_mode (version, mode, person_id, first_record) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(version)
        .bind(mode.word())
        .bind(admin)
        .bind(first)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, ACTION, self, first).await?;
        Ok(Ok(version))
    }
}
