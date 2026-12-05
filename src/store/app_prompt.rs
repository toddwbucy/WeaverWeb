//! **The app prompt's versions** (Spec 2.16, migration `0053`): the
//! repository's `src/claude/app-prompt.md` is the shipped text
//! ([`crate::claude::run::APP_PROMPT`]), and the store keeps the text in
//! use, one append-only row per admin's write. The newest row is in use,
//! and with no row the shipped text is. A `shipped` row holds no text and
//! means the shipped text of the release that runs. The app prompt is
//! distinct from an agent's system prompt, which the agent keeps.
//!
//! Each write takes the identity exclusion, re-checks the admin's session
//! and grant inside its transaction (`admin::authorized`), checks the
//! version the page read, and commits with its `ok` outcome, as every
//! admin write does (Spec 2.13).

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::claude::fixtures::sha256;
use crate::claude::run::{APP_PROMPT, APP_PROMPT_BOUND};
use crate::store::Store;
use crate::store::admin::{Refusal, authorized};
use crate::store::commit::commit_with_outcome;

/// The action every write of the app prompt is audited under.
pub const ACTION: &str = "claude-code app-prompt";

/// **The most earlier versions the page lists**, newest first.
pub const VERSIONS_LISTED: i64 = 50;

/// **The app prompt in use**, as a send carries it and the page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InUse {
    /// The newest row's version, or 0 where none was written: the version
    /// a write checks it read.
    pub version: i64,
    pub text: String,
    pub sha256: String,
    /// Whether the text is the shipped text of the release that runs.
    pub shipped: bool,
}

/// **One version**, as the page lists it.
#[derive(Debug, Clone)]
pub struct Version {
    pub version: i64,
    /// `edited`, `restored` or `shipped`.
    pub source: String,
    /// None for a `shipped` row.
    pub text: Option<String>,
    pub sha256: Option<String>,
    pub bytes: Option<i32>,
    pub restored_from: Option<i64>,
    pub person_id: String,
    pub saved_at: DateTime<Utc>,
}

/// **A write**: an edit saved, an earlier version made current again, or
/// the way back to the shipped text.
#[derive(Debug, Clone, Copy)]
pub enum Write<'a> {
    Edited(&'a str),
    Restored(i64),
    Shipped,
}

/// The shipped text's digest.
pub fn shipped_sha256() -> String {
    sha256(APP_PROMPT.as_bytes())
}

/// The shipped text, in use.
fn shipped(version: i64) -> InUse {
    InUse {
        version,
        text: APP_PROMPT.to_owned(),
        sha256: shipped_sha256(),
        shipped: true,
    }
}

impl Store {
    /// **The app prompt in use**: the newest row's text, or the shipped
    /// text where that row is `shipped` or no row stands.
    pub async fn app_prompt_in_use(&self) -> anyhow::Result<InUse> {
        let row = sqlx::query(
            "SELECT version, text, sha256 FROM claude_app_prompt ORDER BY version DESC LIMIT 1",
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(match row {
            None => shipped(0),
            Some(row) => {
                let version: i64 = row.get("version");
                match (
                    row.get::<Option<String>, _>("text"),
                    row.get::<Option<String>, _>("sha256"),
                ) {
                    (Some(text), Some(sha256)) => InUse {
                        version,
                        text,
                        sha256,
                        shipped: false,
                    },
                    _ => shipped(version),
                }
            }
        })
    }

    /// **The versions written**, newest first, at most
    /// [`VERSIONS_LISTED`].
    pub async fn app_prompt_versions(&self) -> anyhow::Result<Vec<Version>> {
        let rows = sqlx::query(
            "SELECT version, source, text, sha256, bytes, restored_from, person_id, saved_at \
             FROM claude_app_prompt ORDER BY version DESC LIMIT $1",
        )
        .bind(VERSIONS_LISTED)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| Version {
                version: row.get("version"),
                source: row.get("source"),
                text: row.get("text"),
                sha256: row.get("sha256"),
                bytes: row.get("bytes"),
                restored_from: row.get("restored_from"),
                person_id: row.get("person_id"),
                saved_at: row.get("saved_at"),
            })
            .collect())
    }

    /// **Whether a version stands**, the reference a restore names,
    /// resolved before its first record.
    pub async fn app_prompt_version_stands(&self, version: i64) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM claude_app_prompt WHERE version = $1)",
        )
        .bind(version)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **A write of the app prompt**, after its first record: refused stale
    /// where a version was written since `read`, as unchanged where the
    /// text in use would be the same, and for a restore of a version that
    /// does not stand. A restore of a `shipped` row is the way back to the
    /// shipped text. Answers the version written.
    pub async fn app_prompt_write(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        write: Write<'_>,
        read: i64,
    ) -> anyhow::Result<Result<i64, Refusal>> {
        if let Write::Edited(text) = write {
            anyhow::ensure!(
                !text.is_empty() && text.len() <= APP_PROMPT_BOUND,
                "an app prompt is 1 byte to its bound"
            );
        }
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        let head = sqlx::query(
            "SELECT version, text FROM claude_app_prompt ORDER BY version DESC LIMIT 1",
        )
        .fetch_optional(&mut *tx)
        .await?;
        let (head, in_use): (i64, Option<String>) = match head {
            Some(row) => (row.get("version"), row.get("text")),
            None => (0, None),
        };
        if head != read {
            return Ok(Err(Refusal::Stale));
        }
        let (source, text, from) = match write {
            Write::Edited(text) => ("edited", Some(text.to_owned()), None),
            Write::Shipped => ("shipped", None, None),
            Write::Restored(version) => {
                let row = sqlx::query("SELECT text FROM claude_app_prompt WHERE version = $1")
                    .bind(version)
                    .fetch_optional(&mut *tx)
                    .await?;
                match row.map(|row| row.get::<Option<String>, _>("text")) {
                    None => return Ok(Err(Refusal::NoSuchAppPrompt)),
                    Some(None) => ("shipped", None, None),
                    Some(Some(text)) => ("restored", Some(text), Some(version)),
                }
            }
        };
        // **Unchanged**: the shipped text chosen where it is in use, or a
        // text the same as the one in use, whichever way it came.
        let unchanged = match (&text, &in_use) {
            (None, None) => true,
            (Some(text), Some(in_use)) => text == in_use,
            (Some(text), None) => text == APP_PROMPT,
            (None, Some(_)) => false,
        };
        if unchanged {
            return Ok(Err(Refusal::AppPromptUnchanged));
        }
        let version = head + 1;
        sqlx::query(
            "INSERT INTO claude_app_prompt (version, source, text, sha256, bytes, \
             restored_from, person_id, first_record) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(version)
        .bind(source)
        .bind(&text)
        .bind(text.as_deref().map(|text| sha256(text.as_bytes())))
        .bind(text.as_deref().map(|text| text.len() as i32))
        .bind(from)
        .bind(admin)
        .bind(first)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, ACTION, self, first).await?;
        Ok(Ok(version))
    }
}
