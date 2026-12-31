//! conforms: web-a-schema-template-is-kept-as-numbered-versions
//! conforms: web-a-csv-import-lands-whole-or-not-at-all
//!
//! **The rows of the staged schema's tables** (Spec 6.4; migration
//! `0072`): each row versioned, each version the row object's compact
//! spelling as [`crate::schema_file::row`] judged it, under the staged
//! version it was judged by. At most one live row of an agent's table holds
//! a key. A row is removed by a version that holds no value.
//!
//! **Each write takes a write's order** (Spec 2.13), as a state entry's
//! does: its first record before it, then, in one transaction under the
//! identity exclusion held shared, the session and the grant re-checked,
//! the agent's state lock taken, **the staged version the row was judged
//! by still the one staged** and declaring the table, the head read
//! checked, and the rows inserted with the `ok` outcome committed with
//! them. **A CSV import is all or nothing**: every row it carries lands in
//! that one transaction, under the import's one first record, or none
//! does. No value enters a record, a log line or an error.

use chrono::{DateTime, Utc};
use sqlx::{Postgres, Row, Transaction};

use crate::schema_file::{self, row::RowValue};
use crate::store::access::shared_hold;
use crate::store::commit::commit_with_outcome;
use crate::store::state::{authority_stands, lock_state, met};
use crate::store::{AgentId, Store};

/// **A live row the version to be staged does not take**: its table, its
/// key (none where the whole table is refused, as for a changed key column),
/// and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Misfit {
    pub table: String,
    pub key: Option<String>,
    pub why: String,
}

/// Why a table's rows do not fit: the version holds no such table.
pub const NO_SUCH_TABLE: &str = "the version holds no table of this name";

/// The action a person's row edit is audited under (target the row).
pub const SAVE: &str = "state row save";
/// The audit's action for an approval of a row.
pub const APPROVE: &str = "state row approve";
/// The action a row's removal is audited under (target the row).
pub const REMOVE: &str = "state row remove";
/// The action a CSV import is audited under (target the import).
pub const IMPORT: &str = "state rows import";
/// The action removing every live row of a table is audited under (target
/// the agent; each removal version names the record as its first).
pub const CLEAR: &str = "state rows clear";

/// **The rows a page read**, as one digest: SHA-256 over each live row's
/// identity and version, `row_id:version` a line, in the order of the
/// identities. A clear posts it and is refused where the table's live rows
/// under the lock spell another, so a clear removes the rows its confirm
/// counted and no row written since.
pub fn rows_read(rows: &[StateRow]) -> String {
    use sha2::{Digest, Sha256};
    let mut heads: Vec<(&str, i64)> = rows
        .iter()
        .map(|r| (r.row_id.as_str(), r.version))
        .collect();
    heads.sort_unstable();
    let mut hasher = Sha256::new();
    for (row_id, version) in heads {
        hasher.update(format!("{row_id}:{version}\n").as_bytes());
    }
    format!("{:x}", hasher.finalize())
}

/// **How a row version was written.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowSource {
    /// A person's edit on the page.
    Typed,
    /// A CSV import's row.
    Import,
    /// An approval given by Approve (migration 0078): the row's values with
    /// `approved_by` and `approved_at` written.
    Approve,
}

impl RowSource {
    pub fn word(self) -> &'static str {
        match self {
            RowSource::Typed => "typed",
            RowSource::Import => "import",
            RowSource::Approve => "approve",
        }
    }

    fn of(word: &str) -> anyhow::Result<RowSource> {
        Ok(match word {
            "typed" => RowSource::Typed,
            "import" => RowSource::Import,
            "approve" => RowSource::Approve,
            other => anyhow::bail!("a row's source is not known: {other}"),
        })
    }
}

/// **A row version.** `value`, `sha256` and `bytes` are none where the
/// version removes the row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateRow {
    pub row_id: String,
    pub version: i64,
    pub table_name: String,
    /// The key column's value, in its compact spelling.
    pub key: String,
    pub value: Option<String>,
    pub sha256: Option<String>,
    pub bytes: Option<i32>,
    /// The staged schema version the row was judged by.
    pub version_id: String,
    pub source: RowSource,
    pub import_id: Option<String>,
    pub person_id: String,
    pub saved_at: DateTime<Utc>,
}

impl StateRow {
    /// **Whether the row's approval stands** (Spec 6.4, migration 0078):
    /// its head is live and was written by Approve, and its values carry
    /// `approved_by`, the approving person's identity, and `approved_at`,
    /// each in its form. A row typed or imported reads as not approved.
    pub fn approval_stands(&self) -> bool {
        use crate::schema_file::fixed_rows::{
            APPROVED_AT, APPROVED_BY, approved_at_admitted, approved_by_admitted,
        };
        if self.source != RowSource::Approve {
            return false;
        }
        let Some(object) = self.value.as_deref().and_then(|v| {
            serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(v).ok()
        }) else {
            return false;
        };
        let text = |c: &str| object.get(c).and_then(serde_json::Value::as_str);
        text(APPROVED_BY).is_some_and(|by| by == self.person_id && approved_by_admitted(by))
            && text(APPROVED_AT).is_some_and(approved_at_admitted)
    }
}

/// **What a row write did.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowWrote {
    /// Written: a row edit's version, or an import's count of rows written.
    Done(i64),
    /// Another live row of the table holds the key.
    KeyTaken,
    /// The row's head is not the version read; the version now.
    Stale(i64),
    /// The value is the head's, byte for byte.
    Unchanged,
    /// No such live row of the agent and table.
    Unknown,
    /// The staged version is not the one the rows were judged by; the one
    /// staged now. The page judges them again.
    StagingMoved(Option<String>),
    /// The staged version declares no table of the name.
    NoTable,
    /// An import names one key twice; the second row's index from 0.
    KeyTwice(usize),
    /// A clear's table holds other live rows than the page read; how many
    /// it holds now.
    TableMoved(usize),
    /// The session or the grant fell before the write.
    AuthorityGone,
}

/// A row version's columns.
macro_rules! columns {
    () => {
        "row_id, version, table_name, key, value, sha256, bytes, version_id, source, import_id, \
         person_id, saved_at"
    };
}

fn row_of(r: &sqlx::postgres::PgRow) -> anyhow::Result<StateRow> {
    Ok(StateRow {
        row_id: r.get("row_id"),
        version: r.get("version"),
        table_name: r.get("table_name"),
        key: r.get("key"),
        value: r.get("value"),
        sha256: r.get("sha256"),
        bytes: r.get("bytes"),
        version_id: r.get("version_id"),
        source: RowSource::of(r.get("source"))?,
        import_id: r.get("import_id"),
        person_id: r.get("person_id"),
        saved_at: r.get("saved_at"),
    })
}

/// **The live heads of an agent's table**: each row's newest version,
/// those that remove a row left out.
macro_rules! live {
    () => {
        concat!(
            "SELECT ",
            columns!(),
            " FROM (SELECT DISTINCT ON (row_id) * FROM state_row \
             WHERE agent_id = $1 AND table_name = $2 ORDER BY row_id, version DESC) h \
             WHERE NOT removed"
        )
    };
}

/// The staged version, still `judged_by` and declaring `table`; or why not.
async fn staging_stands(
    tx: &mut Transaction<'_, Postgres>,
    agent: &AgentId,
    judged_by: &str,
    table: &str,
) -> anyhow::Result<Result<(), RowWrote>> {
    let staged: Option<(String, String)> = sqlx::query_as(
        "SELECT st.version_id, v.text FROM agent_schema_staged st \
         JOIN schema_version v USING (version_id) WHERE st.agent_id = $1 \
         ORDER BY st.staged_seq DESC LIMIT 1",
    )
    .bind(agent.as_str())
    .fetch_optional(&mut **tx)
    .await?;
    let Some((version_id, text)) = staged else {
        return Ok(Err(RowWrote::StagingMoved(None)));
    };
    if version_id != judged_by {
        return Ok(Err(RowWrote::StagingMoved(Some(version_id))));
    }
    let file = schema_file::parse_saved(text.as_bytes())
        .map_err(|r| anyhow::anyhow!("a staged version does not parse: {r}"))?;
    Ok(if file.table(table).is_some() {
        Ok(())
    } else {
        Err(RowWrote::NoTable)
    })
}

/// A row's head of the agent and table, removed or not, or none.
async fn head_in(
    tx: &mut Transaction<'_, Postgres>,
    agent: &AgentId,
    table: &str,
    row_id: &str,
) -> anyhow::Result<Option<(StateRow, bool)>> {
    let r = sqlx::query(concat!(
        "SELECT ",
        columns!(),
        ", removed FROM state_row WHERE agent_id = $1 AND table_name = $2 \
         AND row_id = $3 ORDER BY version DESC LIMIT 1"
    ))
    .bind(agent.as_str())
    .bind(table)
    .bind(row_id)
    .fetch_optional(&mut **tx)
    .await?;
    r.map(|r| Ok((row_of(&r)?, r.get::<bool, _>("removed"))))
        .transpose()
}

/// The live row of the agent's table holding `key`, or none.
async fn live_with_key(
    tx: &mut Transaction<'_, Postgres>,
    agent: &AgentId,
    table: &str,
    key: &str,
) -> anyhow::Result<Option<StateRow>> {
    sqlx::query(concat!(live!(), " AND key = $3"))
        .bind(agent.as_str())
        .bind(table)
        .bind(key)
        .fetch_optional(&mut **tx)
        .await?
        .as_ref()
        .map(row_of)
        .transpose()
}

#[allow(clippy::too_many_arguments)]
async fn insert_row(
    tx: &mut Transaction<'_, Postgres>,
    row_id: &str,
    version: i64,
    agent: &AgentId,
    table: &str,
    key: &str,
    row: Option<&RowValue>,
    judged_by: &str,
    source: RowSource,
    import_id: Option<&str>,
    person: &str,
    first: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, sha256, bytes, \
         removed, version_id, source, import_id, person_id, first_record) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(row_id)
    .bind(version)
    .bind(agent.as_str())
    .bind(table)
    .bind(key)
    .bind(row.map(RowValue::spelling))
    .bind(row.map(RowValue::sha256))
    .bind(row.map(|r| r.spelling().len() as i32))
    .bind(row.is_none())
    .bind(judged_by)
    .bind(source.word())
    .bind(import_id)
    .bind(person)
    .bind(first)
    .execute(&mut **tx)
    .await
    .map(|_| ())
}

/// **Every live row of an agent judged against the version to be staged**,
/// `text`, read inside the staging's transaction under the agent's state
/// lock (Spec 6.4): a row of a table the version does not hold, a row the
/// table's column rules refuse, and a table holding rows whose key column
/// the staged version `held` names otherwise are each a misfit, so every
/// live row always fits the version staged and no two hold one key. A table
/// whose key column changes is refused whole: its rows are removed or
/// imported again first. Where `held` does not read under today's rules no
/// key column is compared, and a row whose key reads otherwise is itself the
/// misfit. Answers none where every row fits.
pub(crate) async fn misfits_under(
    tx: &mut Transaction<'_, Postgres>,
    agent: &AgentId,
    held: Option<&str>,
    text: &str,
) -> anyhow::Result<Vec<Misfit>> {
    let staging = schema_file::parse_saved(text.as_bytes())
        .map_err(|r| anyhow::anyhow!("a saved version does not parse: {r}"))?;
    // **A staged version that today's rules refuse names no key**, and never
    // holds a good one back: each row is still judged by the key it has.
    let held = held.and_then(|held| schema_file::parse_saved(held.as_bytes()).ok());
    let rows = sqlx::query(concat!(
        "SELECT ",
        columns!(),
        " FROM (SELECT DISTINCT ON (row_id) * FROM state_row WHERE agent_id = $1 \
         ORDER BY row_id, version DESC) h WHERE NOT removed ORDER BY table_name, key, row_id"
    ))
    .bind(agent.as_str())
    .fetch_all(&mut **tx)
    .await?;
    let mut misfits = Vec::new();
    let mut rekeyed: Vec<String> = Vec::new();
    for row in rows.iter().map(row_of) {
        let row = row?;
        let misfit = |key: Option<&str>, why: String| Misfit {
            table: row.table_name.clone(),
            key: key.map(str::to_owned),
            why,
        };
        let Some(table) = staging.table(&row.table_name) else {
            misfits.push(misfit(Some(&row.key), NO_SUCH_TABLE.to_owned()));
            continue;
        };
        let was = held.as_ref().and_then(|h| h.table(&row.table_name));
        if let Some(was) = was.filter(|was| was.key != table.key) {
            if !rekeyed.contains(&row.table_name) {
                rekeyed.push(row.table_name.clone());
                misfits.push(misfit(
                    None,
                    format!(
                        "its key changes from {} to {} while it holds rows; remove its rows first",
                        was.key, table.key
                    ),
                ));
            }
            continue;
        }
        let object: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(row.value.as_deref().unwrap_or("{}"))?;
        match schema_file::row::judge_object(table, &object) {
            Err(refused) => misfits.push(misfit(Some(&row.key), refused.to_string())),
            Ok(judged) if judged.key() != row.key => misfits.push(misfit(
                Some(&row.key),
                "its key reads otherwise under this version".to_owned(),
            )),
            Ok(_) => {}
        }
    }
    Ok(misfits)
}

impl Store {
    /// **The tables an agent's live rows stand in**, by name, each once:
    /// the tables the wide view opens (Spec 6.3, act 3a).
    pub async fn state_tables_with_rows(&self, agent: &AgentId) -> anyhow::Result<Vec<String>> {
        let names: Vec<(String,)> = sqlx::query_as(
            "SELECT DISTINCT table_name FROM (SELECT DISTINCT ON (row_id) table_name, removed \
             FROM state_row WHERE agent_id = $1 ORDER BY row_id, version DESC) h \
             WHERE NOT removed ORDER BY table_name",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(names.into_iter().map(|(n,)| n).collect())
    }

    /// **How many live rows each of an agent's tables holds**, by its
    /// name, in one read: a table holding none is absent (the agent page's
    /// whole database, act 3b).
    pub async fn state_row_counts(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<std::collections::BTreeMap<String, i64>> {
        let counts: Vec<(String, i64)> = sqlx::query_as(
            "SELECT table_name, count(*) FROM (SELECT DISTINCT ON (row_id) table_name, removed \
             FROM state_row WHERE agent_id = $1 ORDER BY row_id, version DESC) h \
             WHERE NOT removed GROUP BY table_name",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(counts.into_iter().collect())
    }

    /// **An agent's table's first `most` live rows**, in the order of
    /// their keys' spellings, and how many it holds in all: the wide view's
    /// bounded read (the Planner's review of #454).
    pub async fn state_rows_first(
        &self,
        agent: &AgentId,
        table: &str,
        most: i64,
    ) -> anyhow::Result<(Vec<StateRow>, i64)> {
        let rows = sqlx::query(concat!(live!(), " ORDER BY key, row_id LIMIT $3"))
            .bind(agent.as_str())
            .bind(table)
            .bind(most)
            .fetch_all(&self.pool)
            .await?
            .iter()
            .map(row_of)
            .collect::<anyhow::Result<Vec<_>>>()?;
        let (all,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM (SELECT DISTINCT ON (row_id) removed FROM state_row \
             WHERE agent_id = $1 AND table_name = $2 ORDER BY row_id, version DESC) h \
             WHERE NOT removed",
        )
        .bind(agent.as_str())
        .bind(table)
        .fetch_one(&self.pool)
        .await?;
        Ok((rows, all))
    }

    /// **An agent's table's live rows**, each its newest version, in the
    /// order of their keys' spellings.
    pub async fn state_rows(&self, agent: &AgentId, table: &str) -> anyhow::Result<Vec<StateRow>> {
        sqlx::query(concat!(live!(), " ORDER BY key, row_id"))
            .bind(agent.as_str())
            .bind(table)
            .fetch_all(&self.pool)
            .await?
            .iter()
            .map(row_of)
            .collect()
    }

    /// **The keys an agent's table held once and holds no more**, as they are
    /// spelled (`row::RowValue::key`): what a person took out or gave another
    /// key, so nothing offered again puts it back.
    pub async fn state_keys_gone(
        &self,
        agent: &AgentId,
        table: &str,
    ) -> anyhow::Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT key FROM state_row WHERE agent_id = $1 AND table_name = $2 \
             EXCEPT SELECT key FROM (SELECT DISTINCT ON (row_id) key, removed FROM state_row \
             WHERE agent_id = $1 AND table_name = $2 ORDER BY row_id, version DESC) h \
             WHERE NOT removed",
        )
        .bind(agent.as_str())
        .bind(table)
        .fetch_all(&self.pool)
        .await?)
    }

    /// **An agent's row's versions**, newest first, its removals among them;
    /// none where the row is another agent's, so a route reading a row named
    /// in its path never shows another agent's row.
    pub async fn state_row_versions(
        &self,
        agent: &AgentId,
        row_id: &str,
    ) -> anyhow::Result<Vec<StateRow>> {
        sqlx::query(concat!(
            "SELECT ",
            columns!(),
            " FROM state_row WHERE agent_id = $1 AND row_id = $2 ORDER BY version DESC"
        ))
        .bind(agent.as_str())
        .bind(row_id)
        .fetch_all(&self.pool)
        .await?
        .iter()
        .map(row_of)
        .collect()
    }

    /// **A person saves a row** of `table` under `row_id`, over the version
    /// `read` (0 for a new row, whose identity the page minted), judged by
    /// the staged version `judged_by`, after its first record ([`SAVE`],
    /// target the row): the staging stands, the head is the one read and
    /// live, no other live row holds the key, and the value is not the
    /// head's.
    #[allow(clippy::too_many_arguments)]
    pub async fn save_state_row(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        judged_by: &str,
        table: &str,
        row_id: &str,
        read: i64,
        row: &RowValue,
        first: &str,
    ) -> anyhow::Result<RowWrote> {
        let mut tx = shared_hold(self).await?;
        if !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(RowWrote::AuthorityGone);
        }
        lock_state(&mut tx, agent).await?;
        if let Err(why) = staging_stands(&mut tx, agent, judged_by, table).await? {
            tx.rollback().await?;
            return Ok(why);
        }
        let head = head_in(&mut tx, agent, table, row_id).await?;
        let version = match (&head, read) {
            (None, 0) => 1,
            (Some((head, false)), read) if read > 0 => {
                if head.version != read {
                    tx.rollback().await?;
                    return Ok(RowWrote::Stale(head.version));
                }
                if head.value.as_deref() == Some(row.spelling()) {
                    tx.rollback().await?;
                    return Ok(RowWrote::Unchanged);
                }
                head.version + 1
            }
            (Some((head, _)), 0) => {
                tx.rollback().await?;
                return Ok(RowWrote::Stale(head.version));
            }
            _ => {
                tx.rollback().await?;
                return Ok(RowWrote::Unknown);
            }
        };
        if let Some(other) = live_with_key(&mut tx, agent, table, row.key()).await?
            && other.row_id != row_id
        {
            tx.rollback().await?;
            return Ok(RowWrote::KeyTaken);
        }
        let inserted = insert_row(
            &mut tx,
            row_id,
            version,
            agent,
            table,
            row.key(),
            Some(row),
            judged_by,
            RowSource::Typed,
            None,
            person,
            first,
        )
        .await;
        if met(&inserted, "state_row_pkey") {
            tx.rollback().await?;
            return Ok(RowWrote::Stale(version));
        }
        inserted?;
        commit_with_outcome(tx, SAVE, self, first).await?;
        Ok(RowWrote::Done(version))
    }

    /// **A person approves a row**, over the version `read`, after its
    /// first record ([`APPROVE`], target the row): `row` is the head's
    /// values with the approval written, saved as the next version with the
    /// source `approve`. The person's session, their `seed` grant and their
    /// `operator` role on the agent are read again inside the write, and a
    /// head moved since `read` answers stale.
    #[allow(clippy::too_many_arguments)]
    pub async fn approve_state_row(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        judged_by: &str,
        table: &str,
        row_id: &str,
        read: i64,
        row: &RowValue,
        first: &str,
    ) -> anyhow::Result<RowWrote> {
        let mut tx = shared_hold(self).await?;
        let operator: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM role_grant g JOIN person p ON p.person_id = g.person_id \
             WHERE g.person_id = $1 AND g.agent_id = $2 AND g.role = 'operator' \
             AND g.revoked_at IS NULL AND p.enabled)",
        )
        .bind(person)
        .bind(agent.as_str())
        .fetch_one(&mut *tx)
        .await?;
        if !operator || !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(RowWrote::AuthorityGone);
        }
        lock_state(&mut tx, agent).await?;
        if let Err(why) = staging_stands(&mut tx, agent, judged_by, table).await? {
            tx.rollback().await?;
            return Ok(why);
        }
        let version = match head_in(&mut tx, agent, table, row_id).await? {
            Some((head, false)) if head.version == read => head.version + 1,
            Some((head, _)) => {
                tx.rollback().await?;
                return Ok(RowWrote::Stale(head.version));
            }
            None => {
                tx.rollback().await?;
                return Ok(RowWrote::Unknown);
            }
        };
        let inserted = insert_row(
            &mut tx,
            row_id,
            version,
            agent,
            table,
            row.key(),
            Some(row),
            judged_by,
            RowSource::Approve,
            None,
            person,
            first,
        )
        .await;
        if met(&inserted, "state_row_pkey") {
            tx.rollback().await?;
            return Ok(RowWrote::Stale(version));
        }
        inserted?;
        commit_with_outcome(tx, APPROVE, self, first).await?;
        Ok(RowWrote::Done(version))
    }

    /// **A person removes a row**, over the version `read`, after its
    /// first record ([`REMOVE`], target the row): a version holding no
    /// value, under the staged version it was last judged by, where the
    /// version staged is still `judged_by`, the one the page showed.
    #[allow(clippy::too_many_arguments)]
    pub async fn remove_state_row(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        judged_by: &str,
        table: &str,
        row_id: &str,
        read: i64,
        first: &str,
    ) -> anyhow::Result<RowWrote> {
        let mut tx = shared_hold(self).await?;
        if !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(RowWrote::AuthorityGone);
        }
        lock_state(&mut tx, agent).await?;
        // The version the page showed still staged and declaring the
        // table, checked under the lock as a save's is (CodeRabbit on #444).
        if let Err(why) = staging_stands(&mut tx, agent, judged_by, table).await? {
            tx.rollback().await?;
            return Ok(why);
        }
        let Some((head, false)) = head_in(&mut tx, agent, table, row_id).await? else {
            tx.rollback().await?;
            return Ok(RowWrote::Unknown);
        };
        if head.version != read {
            tx.rollback().await?;
            return Ok(RowWrote::Stale(head.version));
        }
        let version = head.version + 1;
        let inserted = insert_row(
            &mut tx,
            row_id,
            version,
            agent,
            table,
            &head.key,
            None,
            &head.version_id,
            RowSource::Typed,
            None,
            person,
            first,
        )
        .await;
        if met(&inserted, "state_row_pkey") {
            tx.rollback().await?;
            return Ok(RowWrote::Stale(version));
        }
        inserted?;
        commit_with_outcome(tx, REMOVE, self, first).await?;
        Ok(RowWrote::Done(version))
    }

    /// **A person imports a table's rows** from one CSV file as `import_id`,
    /// judged by the staged version `judged_by`, after the import's one
    /// first record ([`IMPORT`], target the import), all or nothing: no key
    /// twice in the file; a key a live row holds lands as that row's next
    /// version, one whose value is the head's left as it stands; any other
    /// as a new row, its identity minted by the store. Rows the file does
    /// not name stand. Answers the count of rows written.
    #[allow(clippy::too_many_arguments)]
    pub async fn import_state_rows(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        judged_by: &str,
        table: &str,
        import_id: &str,
        rows: &[RowValue],
        first: &str,
    ) -> anyhow::Result<RowWrote> {
        // **A key twice**, found in one pass over the file.
        let mut seen = std::collections::HashSet::with_capacity(rows.len());
        for (n, row) in rows.iter().enumerate() {
            if !seen.insert(row.key()) {
                return Ok(RowWrote::KeyTwice(n));
            }
        }
        let mut tx = shared_hold(self).await?;
        if !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(RowWrote::AuthorityGone);
        }
        lock_state(&mut tx, agent).await?;
        if let Err(why) = staging_stands(&mut tx, agent, judged_by, table).await? {
            tx.rollback().await?;
            return Ok(why);
        }
        // **The table's live rows, read once** under the state lock, keyed by
        // their keys, so an import's cost grows with its rows and the
        // table's, not with their product (the self-check of 2026-12-14).
        let heads: std::collections::HashMap<String, StateRow> = sqlx::query(live!())
            .bind(agent.as_str())
            .bind(table)
            .fetch_all(&mut *tx)
            .await?
            .iter()
            .map(row_of)
            .map(|head| head.map(|h| (h.key.clone(), h)))
            .collect::<anyhow::Result<_>>()?;
        let mut held: Vec<(&RowValue, String, i64)> = Vec::new();
        let mut fresh: Vec<&RowValue> = Vec::new();
        for row in rows {
            match heads.get(row.key()) {
                Some(head) if head.value.as_deref() == Some(row.spelling()) => {}
                Some(head) => held.push((row, head.row_id.clone(), head.version + 1)),
                None => fresh.push(row),
            }
        }
        // The new rows' identities, minted by the store in one query.
        let minted: Vec<String> =
            sqlx::query_scalar("SELECT weaver_key('sr') FROM generate_series(1, $1)")
                .bind(fresh.len() as i64)
                .fetch_all(&mut *tx)
                .await?;
        anyhow::ensure!(
            minted.len() == fresh.len(),
            "the store minted {} of {} row identities",
            minted.len(),
            fresh.len()
        );
        let written: Vec<(&RowValue, String, i64)> = held
            .into_iter()
            .chain(fresh.into_iter().zip(minted).map(|(row, id)| (row, id, 1)))
            .collect();
        // **Every version written in one statement**, the import's whole.
        if !written.is_empty() {
            sqlx::query(
                "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, \
                 sha256, bytes, removed, version_id, source, import_id, person_id, \
                 first_record) \
                 SELECT r, v, $7, $8, k, val, sha, b, false, $9, $10, $11, $12, $13 \
                 FROM UNNEST($1::text[], $2::bigint[], $3::text[], $4::text[], $5::text[], \
                 $6::int[]) AS u(r, v, k, val, sha, b)",
            )
            .bind(written.iter().map(|w| w.1.clone()).collect::<Vec<_>>())
            .bind(written.iter().map(|w| w.2).collect::<Vec<_>>())
            .bind(
                written
                    .iter()
                    .map(|w| w.0.key().to_owned())
                    .collect::<Vec<_>>(),
            )
            .bind(
                written
                    .iter()
                    .map(|w| w.0.spelling().to_owned())
                    .collect::<Vec<_>>(),
            )
            .bind(written.iter().map(|w| w.0.sha256()).collect::<Vec<_>>())
            .bind(
                written
                    .iter()
                    .map(|w| w.0.spelling().len() as i32)
                    .collect::<Vec<_>>(),
            )
            .bind(agent.as_str())
            .bind(table)
            .bind(judged_by)
            .bind(RowSource::Import.word())
            .bind(import_id)
            .bind(person)
            .bind(first)
            .execute(&mut *tx)
            .await?;
        }
        let written = written.len() as i64;
        commit_with_outcome(tx, IMPORT, self, first).await?;
        Ok(RowWrote::Done(written))
    }

    /// **A person removes every live row of a table**, after the clear's
    /// first record ([`CLEAR`], target the agent): under the agent's state
    /// lock, where the version staged is still `judged_by` and the live rows
    /// spell `read` ([`rows_read`]), each row's
    /// next version holds no value, under the staged version it was last
    /// judged by, all in one statement. A table holding no live row is
    /// [`RowWrote::Unchanged`]; other rows than those read,
    /// [`RowWrote::TableMoved`] with the count now. Answers the count of
    /// rows removed. The remedy a staging refused for a changed key column
    /// names (Spec 6.4).
    #[allow(clippy::too_many_arguments)]
    pub async fn clear_state_table(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        judged_by: &str,
        table: &str,
        read: &str,
        first: &str,
    ) -> anyhow::Result<RowWrote> {
        let mut tx = shared_hold(self).await?;
        if !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(RowWrote::AuthorityGone);
        }
        lock_state(&mut tx, agent).await?;
        // The version the page showed still staged and declaring the
        // table, checked under the lock as a save's is (CodeRabbit on #444).
        if let Err(why) = staging_stands(&mut tx, agent, judged_by, table).await? {
            tx.rollback().await?;
            return Ok(why);
        }
        let heads: Vec<StateRow> = sqlx::query(live!())
            .bind(agent.as_str())
            .bind(table)
            .fetch_all(&mut *tx)
            .await?
            .iter()
            .map(row_of)
            .collect::<anyhow::Result<_>>()?;
        // An emptied table first, so it is said as empty and never as rows
        // to read again (the Planner's review of #444).
        if heads.is_empty() {
            tx.rollback().await?;
            return Ok(RowWrote::Unchanged);
        }
        if rows_read(&heads) != read {
            tx.rollback().await?;
            return Ok(RowWrote::TableMoved(heads.len()));
        }
        sqlx::query(
            "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, \
             sha256, bytes, removed, version_id, source, import_id, person_id, first_record) \
             SELECT r, v, $5, $6, k, NULL, NULL, NULL, true, j, $7, NULL, $8, $9 \
             FROM UNNEST($1::text[], $2::bigint[], $3::text[], $4::text[]) AS u(r, v, k, j)",
        )
        .bind(heads.iter().map(|h| h.row_id.clone()).collect::<Vec<_>>())
        .bind(heads.iter().map(|h| h.version + 1).collect::<Vec<_>>())
        .bind(heads.iter().map(|h| h.key.clone()).collect::<Vec<_>>())
        .bind(
            heads
                .iter()
                .map(|h| h.version_id.clone())
                .collect::<Vec<_>>(),
        )
        .bind(agent.as_str())
        .bind(table)
        .bind(RowSource::Typed.word())
        .bind(person)
        .bind(first)
        .execute(&mut *tx)
        .await?;
        let cleared = heads.len() as i64;
        commit_with_outcome(tx, CLEAR, self, first).await?;
        Ok(RowWrote::Done(cleared))
    }
}
