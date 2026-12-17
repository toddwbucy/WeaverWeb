//! conforms: web-a-schema-template-is-kept-as-numbered-versions
//!
//! **Schema templates and the schema staged for an agent** (Spec 6.4;
//! migration `0072`; the operator's rulings of 2026-12-11 and 2026-12-12):
//! the library of `schema.toml` files, server-wide, each template a name
//! and its numbered versions, each version the file's text as written with
//! its SHA-256, never changed; and, for each agent, the version staged for
//! the move, replaceable until the move lays it.
//!
//! **A person's write takes a write's order** (Spec 2.13), as a state
//! entry's does ([`crate::store::state`]): its first record before it,
//! then, in one transaction under the identity exclusion held shared, the
//! session and a live grant carrying [`state::WRITE_LINE`] on the agent of
//! the page re-checked, the agent's state lock taken, the version read
//! checked, and the row inserted with its `ok` outcome committed with it.
//! **Only a file the schema file's parse accepts is saved**
//! ([`crate::schema_file::parse`]); whether its queries prove is the page's
//! to show, not a condition of the save.

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::schema_file;
use crate::store::access::shared_hold;
use crate::store::commit::commit_with_outcome;
use crate::store::state::{self, authority_stands, lock_state, met};
use crate::store::state_row;
use crate::store::{AgentId, Store};

/// The action a template's making is audited under (target the template).
pub const NEW: &str = "schema new";
/// The action a version's save is audited under (target the version).
pub const SAVE: &str = "schema version save";
/// The action a staging is audited under (target the agent).
pub const STAGE: &str = "schema stage";

/// Template 1, made by the migration.
pub const TEMPLATE_1_SCHEMA: &str = "sc-0000000000000001";
/// Template 1's first version, made by migration `0072`: the agent's
/// template 1, which declares no `routes` and so is not laid.
pub const TEMPLATE_1_VERSION: &str = "sv-0000000000000001";
/// Template 1's second version, made by migration `0077`: the first and
/// `routes` ([`crate::schema_file::TEMPLATE_1_V2`]).
pub const TEMPLATE_1_V2_VERSION: &str = "sv-0000000000000002";
/// The most bytes a template's name holds, on one line.
pub const NAME_BYTES: usize = 100;

/// **How a version was written.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionSource {
    /// Made by the migration (template 1).
    Template,
    /// Saved from the Structure form.
    Form,
    /// Saved from the whole-file editor.
    File,
}

impl VersionSource {
    pub fn word(self) -> &'static str {
        match self {
            VersionSource::Template => "template",
            VersionSource::Form => "form",
            VersionSource::File => "file",
        }
    }

    fn of(word: &str) -> anyhow::Result<VersionSource> {
        Ok(match word {
            "template" => VersionSource::Template,
            "form" => VersionSource::Form,
            "file" => VersionSource::File,
            other => anyhow::bail!("a schema version's source is not known: {other}"),
        })
    }
}

/// **A template**, with its newest version's number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub schema_id: String,
    pub name: String,
    /// None for template 1.
    pub person_id: Option<String>,
    pub made_at: DateTime<Utc>,
    pub newest: i64,
}

/// **A template's version**, its text whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaVersion {
    pub version_id: String,
    pub schema_id: String,
    pub version: i64,
    pub text: String,
    pub sha256: String,
    pub bytes: i32,
    /// The version shown when this one was saved, of any template.
    pub based_on: Option<String>,
    pub source: VersionSource,
    /// None for template 1.
    pub person_id: Option<String>,
    pub saved_at: DateTime<Utc>,
}

/// **The version staged for an agent**, with its template's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub staged_seq: i64,
    pub schema_name: String,
    pub version: SchemaVersion,
    pub person_id: String,
    pub staged_at: DateTime<Utc>,
}

/// **What a template's write did.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaWrote {
    /// Saved, as the version of this number.
    Done(i64),
    /// The file's parse refused it; nothing saved.
    Refused(schema_file::Refused),
    /// The name is empty, over [`NAME_BYTES`] or not on one line.
    BadName,
    /// Another template holds the name, without regard to case.
    NameTaken,
    /// The newest version is not the one read; the number now.
    Stale(i64),
    /// The text is the template's newest version's, byte for byte.
    Unchanged,
    /// No such template, or the version based on is not known.
    Unknown,
    /// The session or the grant fell before the write.
    AuthorityGone,
}

/// **What a staging did.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageWrote {
    /// Staged, as this staging's sequence number.
    Done(i64),
    /// The staged version is not the one read; the one staged now.
    Stale(Option<String>),
    /// The version is the one staged already.
    Unchanged,
    /// No such version.
    Unknown,
    /// The session or the grant fell before the write.
    AuthorityGone,
    /// Live rows the version does not take, each named (Spec 6.4): nothing
    /// is staged until every row fits.
    Misfits(Vec<state_row::Misfit>),
    /// A lay of the version named is answered on the agent (Spec 6.4,
    /// 7.9): a staged version is replaceable only until then, since a
    /// changed schema is a new agent.
    Laid(String),
}

/// Whether a template's name is 1 to [`NAME_BYTES`] bytes with no control
/// character: no line break, and no NUL, which the store's text refuses
/// after the write's first record.
pub fn name_fits(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= NAME_BYTES && !name.chars().any(char::is_control)
}

/// A version's columns, of `schema_version v`.
macro_rules! version_columns {
    () => {
        "v.version_id, v.schema_id, v.version, v.text, v.sha256, v.bytes, v.based_on, \
         v.source, v.person_id, v.saved_at"
    };
}

fn version_of(row: &sqlx::postgres::PgRow) -> anyhow::Result<SchemaVersion> {
    Ok(SchemaVersion {
        version_id: row.get("version_id"),
        schema_id: row.get("schema_id"),
        version: row.get("version"),
        text: row.get("text"),
        sha256: row.get("sha256"),
        bytes: row.get("bytes"),
        based_on: row.get("based_on"),
        source: VersionSource::of(row.get("source"))?,
        person_id: row.get("person_id"),
        saved_at: row.get("saved_at"),
    })
}

#[allow(clippy::too_many_arguments)]
async fn insert_version(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    version_id: &str,
    schema_id: &str,
    version: i64,
    text: &str,
    based_on: Option<&str>,
    source: VersionSource,
    person: &str,
    first: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO schema_version (version_id, schema_id, version, text, sha256, bytes, \
         based_on, source, person_id, first_record) \
         VALUES ($1, $2, $3, $4, encode(sha256(convert_to($4, 'UTF8')), 'hex'), \
         octet_length($4), $5, $6, $7, $8)",
    )
    .bind(version_id)
    .bind(schema_id)
    .bind(version)
    .bind(text)
    .bind(based_on)
    .bind(source.word())
    .bind(person)
    .bind(first)
    .execute(&mut **tx)
    .await
    .map(|_| ())
}

impl Store {
    /// **The library**: every template, by name without regard to case,
    /// each with its newest version's number.
    pub async fn schema_templates(&self) -> anyhow::Result<Vec<Template>> {
        let rows = sqlx::query(
            "SELECT s.schema_id, s.name, s.person_id, s.made_at, max(v.version) AS newest \
             FROM schema s JOIN schema_version v USING (schema_id) \
             GROUP BY s.schema_id ORDER BY lower(s.name), s.schema_id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| Template {
                schema_id: r.get("schema_id"),
                name: r.get("name"),
                person_id: r.get("person_id"),
                made_at: r.get("made_at"),
                newest: r.get("newest"),
            })
            .collect())
    }

    /// **A template's versions**, newest first.
    pub async fn schema_versions(&self, schema_id: &str) -> anyhow::Result<Vec<SchemaVersion>> {
        sqlx::query(concat!(
            "SELECT ",
            version_columns!(),
            " FROM schema_version v WHERE v.schema_id = $1 ORDER BY v.version DESC"
        ))
        .bind(schema_id)
        .fetch_all(&self.pool)
        .await?
        .iter()
        .map(version_of)
        .collect()
    }

    /// **One version**, by its identity.
    pub async fn schema_version(&self, version_id: &str) -> anyhow::Result<Option<SchemaVersion>> {
        sqlx::query(concat!(
            "SELECT ",
            version_columns!(),
            " FROM schema_version v WHERE v.version_id = $1"
        ))
        .bind(version_id)
        .fetch_optional(&self.pool)
        .await?
        .as_ref()
        .map(version_of)
        .transpose()
    }

    /// **The version staged for an agent**, or none where none was staged.
    pub async fn staged_schema(&self, agent: &AgentId) -> anyhow::Result<Option<Staged>> {
        let row = sqlx::query(concat!(
            "SELECT st.staged_seq, st.person_id AS staged_by, st.staged_at, s.name, ",
            version_columns!(),
            " FROM agent_schema_staged st JOIN schema_version v USING (version_id) \
             JOIN schema s ON s.schema_id = v.schema_id \
             WHERE st.agent_id = $1 ORDER BY st.staged_seq DESC LIMIT 1"
        ))
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| {
            Ok(Staged {
                staged_seq: r.get("staged_seq"),
                schema_name: r.get("name"),
                version: version_of(&r)?,
                person_id: r.get("staged_by"),
                staged_at: r.get("staged_at"),
            })
        })
        .transpose()
    }

    /// **A person makes a template** under `schema_id`, its version 1
    /// under `version_id`, from the page of `agent`, after its first
    /// record ([`NEW`], target the template): the name fits and is free,
    /// the text parses, and `based_on`, where named, is a version.
    #[allow(clippy::too_many_arguments)]
    pub async fn new_schema(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        schema_id: &str,
        name: &str,
        version_id: &str,
        text: &str,
        source: VersionSource,
        based_on: Option<&str>,
        first: &str,
    ) -> anyhow::Result<SchemaWrote> {
        if !name_fits(name) {
            return Ok(SchemaWrote::BadName);
        }
        if let Err(r) = schema_file::parse(text.as_bytes()) {
            return Ok(SchemaWrote::Refused(r));
        }
        anyhow::ensure!(
            source != VersionSource::Template,
            "a person writes no template"
        );
        let mut tx = shared_hold(self).await?;
        if !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(SchemaWrote::AuthorityGone);
        }
        if let Some(based_on) = based_on {
            let known: Option<String> =
                sqlx::query_scalar("SELECT version_id FROM schema_version WHERE version_id = $1")
                    .bind(based_on)
                    .fetch_optional(&mut *tx)
                    .await?;
            if known.is_none() {
                tx.rollback().await?;
                return Ok(SchemaWrote::Unknown);
            }
        }
        let made = sqlx::query(
            "INSERT INTO schema (schema_id, name, person_id, first_record) VALUES ($1, $2, $3, $4)",
        )
        .bind(schema_id)
        .bind(name)
        .bind(person)
        .bind(first)
        .execute(&mut *tx)
        .await
        .map(|_| ());
        if met(&made, "schema_one_name") {
            tx.rollback().await?;
            return Ok(SchemaWrote::NameTaken);
        }
        made?;
        insert_version(
            &mut tx, version_id, schema_id, 1, text, based_on, source, person, first,
        )
        .await?;
        commit_with_outcome(tx, NEW, self, first).await?;
        Ok(SchemaWrote::Done(1))
    }

    /// **A person saves a template's next version** under `version_id`,
    /// over the newest number `read` the page showed, based on the version
    /// it showed (`based_on`, of any template), after its first record
    /// ([`SAVE`], target the version): the text parses and is not the
    /// newest version's byte for byte, though it may be `based_on`'s where
    /// that is another template's. Saving never changes a version.
    #[allow(clippy::too_many_arguments)]
    pub async fn save_schema_version(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        schema_id: &str,
        version_id: &str,
        text: &str,
        source: VersionSource,
        based_on: &str,
        read: i64,
        first: &str,
    ) -> anyhow::Result<SchemaWrote> {
        if let Err(r) = schema_file::parse(text.as_bytes()) {
            return Ok(SchemaWrote::Refused(r));
        }
        anyhow::ensure!(
            source != VersionSource::Template,
            "a person writes no template"
        );
        let mut tx = shared_hold(self).await?;
        if !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(SchemaWrote::AuthorityGone);
        }
        let newest: Option<(i64, String)> = sqlx::query_as(
            "SELECT version, text FROM schema_version WHERE schema_id = $1 \
             ORDER BY version DESC LIMIT 1",
        )
        .bind(schema_id)
        .fetch_optional(&mut *tx)
        .await?;
        let based: Option<String> =
            sqlx::query_scalar("SELECT version_id FROM schema_version WHERE version_id = $1")
                .bind(based_on)
                .fetch_optional(&mut *tx)
                .await?;
        let (Some((newest, newest_text)), Some(_)) = (newest, based) else {
            tx.rollback().await?;
            return Ok(SchemaWrote::Unknown);
        };
        if newest != read {
            tx.rollback().await?;
            return Ok(SchemaWrote::Stale(newest));
        }
        if newest_text == text {
            tx.rollback().await?;
            return Ok(SchemaWrote::Unchanged);
        }
        let version = newest + 1;
        let inserted = insert_version(
            &mut tx,
            version_id,
            schema_id,
            version,
            text,
            Some(based_on),
            source,
            person,
            first,
        )
        .await;
        if met(&inserted, "schema_version_one_row_per_version") {
            tx.rollback().await?;
            return Ok(SchemaWrote::Stale(version));
        }
        inserted?;
        commit_with_outcome(tx, SAVE, self, first).await?;
        Ok(SchemaWrote::Done(version))
    }

    /// **A person stages a version for an agent**, over the staged version
    /// `read` the page showed (none where none), after its first record
    /// ([`STAGE`], target the agent), under the agent's state lock. Rows
    /// saved under the version staged before stay, read by their own rule.
    pub async fn stage_schema(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        version_id: &str,
        read: Option<&str>,
        first: &str,
    ) -> anyhow::Result<StageWrote> {
        let mut tx = shared_hold(self).await?;
        if !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(StageWrote::AuthorityGone);
        }
        lock_state(&mut tx, agent).await?;
        let known: Option<String> =
            sqlx::query_scalar("SELECT version_id FROM schema_version WHERE version_id = $1")
                .bind(version_id)
                .fetch_optional(&mut *tx)
                .await?;
        if known.is_none() {
            tx.rollback().await?;
            return Ok(StageWrote::Unknown);
        }
        let current: Option<String> = sqlx::query_scalar(
            "SELECT version_id FROM agent_schema_staged WHERE agent_id = $1 \
             ORDER BY staged_seq DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        if current.as_deref() != read {
            tx.rollback().await?;
            return Ok(StageWrote::Stale(current));
        }
        if current.as_deref() == Some(version_id) {
            tx.rollback().await?;
            return Ok(StageWrote::Unchanged);
        }
        // **No other version once a lay is answered** (Spec 6.4, 7.9).
        let laid: Option<String> = sqlx::query_scalar(
            "SELECT l.version_id FROM schema_lay l JOIN schema_lay_answer a USING (first_record) \
             WHERE l.agent_id = $1 ORDER BY a.answered_at DESC, l.asked_at DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(laid) = laid
            && laid != version_id
        {
            tx.rollback().await?;
            return Ok(StageWrote::Laid(laid));
        }
        // **Every live row judged against the version**, under the lock.
        let text_of = |v: &str| {
            sqlx::query_scalar::<_, String>("SELECT text FROM schema_version WHERE version_id = $1")
                .bind(v.to_owned())
        };
        let text = text_of(version_id).fetch_one(&mut *tx).await?;
        let held = match current.as_deref() {
            Some(current) => Some(text_of(current).fetch_one(&mut *tx).await?),
            None => None,
        };
        let misfits = state_row::misfits_under(&mut tx, agent, held.as_deref(), &text).await?;
        if !misfits.is_empty() {
            tx.rollback().await?;
            return Ok(StageWrote::Misfits(misfits));
        }
        let seq: i64 = sqlx::query_scalar(
            "INSERT INTO agent_schema_staged (agent_id, version_id, person_id, first_record) \
             VALUES ($1, $2, $3, $4) RETURNING staged_seq",
        )
        .bind(agent.as_str())
        .bind(version_id)
        .bind(person)
        .bind(first)
        .fetch_one(&mut *tx)
        .await?;
        commit_with_outcome(tx, STAGE, self, first).await?;
        Ok(StageWrote::Done(seq))
    }
}

/// The line a writer's grant carries, the state's own.
pub const WRITE_LINE: &str = state::WRITE_LINE;
