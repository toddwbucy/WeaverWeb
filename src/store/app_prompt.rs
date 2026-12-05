//! **The app prompts' versions** (Spec 2.16, migrations `0053` and `0054`):
//! each mode has its own app prompt. The repository's
//! `src/claude/app-prompt.md` and `src/claude/app-prompt-development.md`
//! are the shipped texts ([`crate::claude::run::shipped`]), and the store
//! keeps the text in use, one append-only row per admin's write, numbered
//! within its mode. A mode's newest row is in use, and with no row its
//! shipped text is. A `shipped` row holds no text and means its mode's
//! shipped text of the release that runs. The app prompt is
//! distinct from an agent's system prompt, which the agent keeps.
//!
//! Each write takes the identity exclusion, re-checks the admin's session
//! and grant inside its transaction (`admin::authorized`), checks the
//! version the page read, and commits with its `ok` outcome, as every
//! admin write does (Spec 2.13).

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::claude::config::Mode;
use crate::claude::fixtures::sha256;
use crate::claude::run::{APP_PROMPT_BOUND, shipped as shipped_text};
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

/// The shipped text's digest, of `mode`.
pub fn shipped_sha256(mode: Mode) -> String {
    sha256(shipped_text(mode).as_bytes())
}

/// The shipped text of `mode`, in use.
fn shipped(mode: Mode, version: i64) -> InUse {
    InUse {
        version,
        text: shipped_text(mode).to_owned(),
        sha256: shipped_sha256(mode),
        shipped: true,
    }
}

/// **The text in use, from the newest version** as [`Store::app_prompt_versions`]
/// read it: its text where it holds one, or the shipped text where none
/// stands or the newest holds none, as [`Store::app_prompt_in_use`] reads it.
pub fn in_use_of(mode: Mode, newest: Option<&Version>) -> InUse {
    match newest {
        None => shipped(mode, 0),
        Some(v) => match (&v.text, &v.sha256) {
            (Some(text), Some(sha256)) => InUse {
                version: v.version,
                text: text.clone(),
                sha256: sha256.clone(),
                shipped: false,
            },
            _ => shipped(mode, v.version),
        },
    }
}

/// The app prompt in use in `mode` from its newest row's version, text and
/// digest, or its shipped text where that row is `shipped` or none stands.
fn in_use_row(mode: Mode, newest: Option<(i64, Option<String>, Option<String>)>) -> InUse {
    match newest {
        None => shipped(mode, 0),
        Some((version, Some(text), Some(sha256))) => InUse {
            version,
            text,
            sha256,
            shipped: false,
        },
        Some((version, _, _)) => shipped(mode, version),
    }
}

impl Store {
    /// **The app prompt in use in `mode`**: its newest row's text, or its
    /// shipped text where that row is `shipped` or no row stands.
    pub async fn app_prompt_in_use(&self, mode: Mode) -> anyhow::Result<InUse> {
        let row = sqlx::query(
            "SELECT version, text, sha256 FROM claude_app_prompt WHERE mode = $1 \
             ORDER BY version DESC LIMIT 1",
        )
        .bind(mode.word())
        .fetch_optional(&self.pool)
        .await?;
        Ok(in_use_row(
            mode,
            row.map(|row| (row.get("version"), row.get("text"), row.get("sha256"))),
        ))
    }

    /// **A send's start** (Spec 2.16): the mode in use (the newest
    /// switch's, app where none stands) and that mode's app prompt in use,
    /// read in one statement and so in one snapshot of the store.
    pub async fn claude_send_start(&self) -> anyhow::Result<(Mode, InUse)> {
        let row = sqlx::query(
            "WITH m AS (SELECT COALESCE((SELECT mode FROM claude_mode \
                ORDER BY version DESC LIMIT 1), 'app') AS mode) \
             SELECT m.mode, p.version, p.text, p.sha256 FROM m LEFT JOIN LATERAL \
               (SELECT version, text, sha256 FROM claude_app_prompt \
                 WHERE claude_app_prompt.mode = m.mode ORDER BY version DESC LIMIT 1) p ON true",
        )
        .fetch_one(&self.pool)
        .await?;
        let mode = Mode::of(row.get::<String, _>("mode").as_str())
            .ok_or_else(|| anyhow::anyhow!("a mode the store holds is not known"))?;
        let version: Option<i64> = row.get("version");
        Ok((
            mode,
            in_use_row(
                mode,
                version.map(|version| (version, row.get("text"), row.get("sha256"))),
            ),
        ))
    }

    /// **The versions written in `mode`**, newest first, at most
    /// [`VERSIONS_LISTED`]. The newest is the one in use ([`in_use_of`]),
    /// so a page that draws both reads them once.
    pub async fn app_prompt_versions(&self, mode: Mode) -> anyhow::Result<Vec<Version>> {
        let rows = sqlx::query(
            "SELECT version, source, text, sha256, bytes, restored_from, person_id, saved_at \
             FROM claude_app_prompt WHERE mode = $1 ORDER BY version DESC LIMIT $2",
        )
        .bind(mode.word())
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
    pub async fn app_prompt_version_stands(
        &self,
        mode: Mode,
        version: i64,
    ) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM claude_app_prompt WHERE mode = $1 AND version = $2)",
        )
        .bind(mode.word())
        .bind(version)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **A write of `mode`'s app prompt**, after its first record: refused stale
    /// where a version was written since `read`, as unchanged where the
    /// text in use would be the same, and for a restore of a version that
    /// does not stand. A restore of a `shipped` row is the way back to the
    /// shipped text. Answers the version written.
    pub async fn app_prompt_write(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        mode: Mode,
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
            "SELECT version, text FROM claude_app_prompt WHERE mode = $1 \
             ORDER BY version DESC LIMIT 1",
        )
        .bind(mode.word())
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
                let row = sqlx::query(
                    "SELECT text FROM claude_app_prompt WHERE mode = $1 AND version = $2",
                )
                .bind(mode.word())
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
            (Some(text), None) => text == shipped_text(mode),
            (None, Some(_)) => false,
        };
        if unchanged {
            return Ok(Err(Refusal::AppPromptUnchanged));
        }
        let version = head + 1;
        sqlx::query(
            "INSERT INTO claude_app_prompt (mode, version, source, text, sha256, bytes, \
             restored_from, person_id, first_record) \
             VALUES ($9, $1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(version)
        .bind(source)
        .bind(&text)
        .bind(text.as_deref().map(|text| sha256(text.as_bytes())))
        .bind(text.as_deref().map(|text| text.len() as i32))
        .bind(from)
        .bind(admin)
        .bind(first)
        .bind(mode.word())
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, ACTION, self, first).await?;
        Ok(Ok(version))
    }
}
