//! conforms: web-the-prepared-state-is-kept-in-weaver-web
//!
//! **An agent's prepared state** (Spec 6.4; migration `0068`; the
//! operator's design of 2026-12-10): the entries a person declares, each a
//! key, a sentence and a shape, versioned; each entry's drafted values,
//! versioned, each its compact spelling with its digest and size; a change
//! Claude Code made over a value it did not read, held for a person's
//! confirm; and the record of a seed beside its first record. Every table
//! is append-only.
//!
//! **A person's write takes a write's order** (Spec 2.13), as the system
//! prompt's save does: its first record before it, then, in one
//! transaction under the identity exclusion held shared, the session and a
//! live grant carrying [`WRITE_LINE`] on the agent re-checked, the agent's
//! state lock taken, the head the write was made over checked, and the row
//! inserted with its `ok` outcome committed with it. **No value enters a
//! record, a log line or an error**: a value stands in its draft's row
//! alone.
//!
//! **Claude Code's write is the turn's own**, as a proposal is (`0061`):
//! made inside the turn's end, with no first record, it lands as the next
//! version where it was made over the head, and is held otherwise, never
//! landing by itself (the operator's rule of 2026-12-10).

use chrono::{DateTime, Utc};
use sqlx::{Postgres, Row, Transaction};

use crate::state_value::{self, ENTRIES_MOST, Shape, Written};
use crate::store::access::{shared_hold, verbs_granted_in};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::commit::commit_with_outcome;
use crate::store::identity::session_stands;
use crate::store::{AgentId, Store};

/// The action a declaring is audited under.
pub const DECLARE: &str = "state entry declare";
/// The action a revising is audited under.
pub const REVISE: &str = "state entry revise";
/// The action a retiring is audited under.
pub const RETIRE: &str = "state entry retire";
/// The action a person's draft is audited under.
pub const DRAFT: &str = "state draft save";
/// The action a confirm of a held change is audited under.
pub const CONFIRM: &str = "state held confirm";
/// The action a discard of a held change is audited under.
pub const DISCARD: &str = "state held discard";

/// **The line a writer's grant carries**: the system prompt's, the line
/// the seed runs, so a person who may seed the agent may prepare what is
/// seeded, and an observer, whose seeded role never carries it, reads.
pub const WRITE_LINE: &str = "seed";

/// **The agent's state lock**, the advisory class every write of an
/// agent's prepared state takes, with the agent's `hashtext`, after the
/// identity exclusion. Under it the live entries' count and their keys are
/// read and written as one.
pub const STATE_LOCK_CLASS: i32 = i32::from_be_bytes(*b"wsta");

/// **A declared entry**, its newest version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub entry_id: String,
    pub version: i64,
    pub key: String,
    pub sentence: String,
    pub shape: Shape,
    pub person_id: String,
    pub saved_at: DateTime<Utc>,
}

/// **Where a draft came from.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Typed or pasted into the entry's box.
    Typed,
    /// Loaded from a file.
    File,
    /// Written by Claude Code in a turn.
    Claude,
}

impl Source {
    /// The word the table and the page say.
    pub fn word(self) -> &'static str {
        match self {
            Source::Typed => "typed",
            Source::File => "file",
            Source::Claude => "claude",
        }
    }

    fn of(word: &str) -> anyhow::Result<Source> {
        match word {
            "typed" => Ok(Source::Typed),
            "file" => Ok(Source::File),
            "claude" => Ok(Source::Claude),
            other => anyhow::bail!("a draft's source is not known: {other}"),
        }
    }
}

/// **A person's source**: a person's own draft is typed or from a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonSource {
    Typed,
    File,
}

impl From<PersonSource> for Source {
    fn from(s: PersonSource) -> Source {
        match s {
            PersonSource::Typed => Source::Typed,
            PersonSource::File => Source::File,
        }
    }
}

/// **One drafted value** of an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub version: i64,
    /// The compact spelling, the board's own.
    pub value: String,
    pub sha256: String,
    pub bytes: i32,
    pub source: Source,
    pub turn_id: Option<String>,
    pub person_id: String,
    pub saved_at: DateTime<Utc>,
}

/// **A change held for a person's confirm**, not acted on yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub held_id: String,
    pub entry_id: String,
    /// The version Claude Code read, 0 for none.
    pub base: i64,
    /// The head standing when the turn's write was read back.
    pub head_then: i64,
    pub value: String,
    pub sha256: String,
    pub bytes: i32,
    pub turn_id: String,
    /// The turn's place in its conversation, from 1, as its box names it.
    pub turn_sequence: i32,
    pub made_at: DateTime<Utc>,
}

/// **The outcome of a person's write.**
#[derive(Debug, PartialEq, Eq)]
pub enum Wrote {
    /// The version written: an entry's, or a draft's.
    Done(i64),
    /// The session, or the grant carrying [`WRITE_LINE`], ended before the
    /// write.
    AuthorityGone,
    /// A version was written since the page was read: the head now.
    Stale(i64),
    /// The write would change nothing.
    Unchanged,
    /// No live entry of the agent by that identity, or no held change of it
    /// not acted on.
    Unknown,
    /// A live entry of the agent already has the key.
    KeyTaken,
    /// The agent has [`ENTRIES_MOST`] live entries.
    Full,
    /// The value is not of the entry's declared shape.
    Misfit,
}

/// **What became of Claude Code's write of one entry.**
#[derive(Debug, PartialEq, Eq)]
pub enum FromClaude {
    /// Made over the head: landed as this version.
    Landed(i64),
    /// Made over a head it did not read: held, by this identity.
    Held(String),
    /// No live entry of the agent by that identity.
    Unknown,
    /// The value is not of the entry's declared shape.
    Misfit,
}

/// **One entry a seed sent**, in the order sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedEntry {
    pub entry_id: String,
    pub entry_version: i64,
    pub draft_version: i64,
    pub key: String,
    pub sha256: String,
    pub bytes: i32,
}

/// The agent's state lock, held to the transaction's end.
pub(crate) async fn lock_state(
    tx: &mut Transaction<'_, Postgres>,
    agent: &AgentId,
) -> anyhow::Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock($1, hashtext($2))")
        .bind(STATE_LOCK_CLASS)
        .bind(agent.as_str())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// The session and a live grant carrying [`WRITE_LINE`], re-checked inside
/// the write's transaction.
pub(crate) async fn authority_stands(
    tx: &mut Transaction<'_, Postgres>,
    session_id: i64,
    person: &str,
    agent: &AgentId,
) -> anyhow::Result<bool> {
    if !session_stands(tx, session_id, person).await? {
        return Ok(false);
    }
    Ok(verbs_granted_in(tx, person, agent)
        .await?
        .is_some_and(|verbs| verbs.contains(WRITE_LINE)))
}

fn entry_of(row: &sqlx::postgres::PgRow) -> anyhow::Result<Entry> {
    let shape: String = row.get("shape");
    Ok(Entry {
        entry_id: row.get("entry_id"),
        version: row.get("version"),
        key: row.get("key"),
        sentence: row.get("sentence"),
        shape: Shape::of(&shape)
            .ok_or_else(|| anyhow::anyhow!("an entry's shape is not known: {shape}"))?,
        person_id: row.get("person_id"),
        saved_at: row.get("saved_at"),
    })
}

fn draft_of(row: &sqlx::postgres::PgRow) -> anyhow::Result<Draft> {
    let source: String = row.get("source");
    Ok(Draft {
        version: row.get("version"),
        value: row.get("value"),
        sha256: row.get("sha256"),
        bytes: row.get("bytes"),
        source: Source::of(&source)?,
        turn_id: row.get("turn_id"),
        person_id: row.get("person_id"),
        saved_at: row.get("saved_at"),
    })
}

/// **The live entries**, newest versions, in the order first declared: the
/// order the page shows them and a seed sends them.
const LIVE: &str = "SELECT e.entry_id, e.version, e.key, e.sentence, e.shape, e.person_id, \
     e.saved_at FROM (SELECT DISTINCT ON (entry_id) * FROM state_entry WHERE agent_id = $1 \
     ORDER BY entry_id, version DESC) e \
     JOIN (SELECT entry_id, min(saved_at) AS first_at FROM state_entry WHERE agent_id = $1 \
           GROUP BY entry_id) f USING (entry_id) \
     WHERE NOT e.retired ORDER BY f.first_at, e.entry_id";

/// An entry's newest version of the agent, retired or not, or none.
async fn entry_head_in(
    tx: &mut Transaction<'_, Postgres>,
    agent: &AgentId,
    entry_id: &str,
) -> anyhow::Result<Option<(Entry, bool)>> {
    let row = sqlx::query(
        "SELECT entry_id, version, key, sentence, shape, retired, person_id, saved_at \
         FROM state_entry WHERE agent_id = $1 AND entry_id = $2 ORDER BY version DESC LIMIT 1",
    )
    .bind(agent.as_str())
    .bind(entry_id)
    .fetch_optional(&mut **tx)
    .await?;
    row.map(|row| Ok((entry_of(&row)?, row.get::<bool, _>("retired"))))
        .transpose()
}

/// An entry's newest draft version, 0 where none, and its digest.
async fn draft_head_in(
    tx: &mut Transaction<'_, Postgres>,
    entry_id: &str,
) -> anyhow::Result<(i64, Option<String>)> {
    let row = sqlx::query(
        "SELECT version, sha256 FROM state_draft WHERE entry_id = $1 \
         ORDER BY version DESC LIMIT 1",
    )
    .bind(entry_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(match row {
        Some(row) => (row.get("version"), Some(row.get("sha256"))),
        None => (0, None),
    })
}

#[allow(clippy::too_many_arguments)]
async fn insert_draft(
    tx: &mut Transaction<'_, Postgres>,
    draft_id: &str,
    entry_id: &str,
    version: i64,
    value: &Written,
    source: Source,
    turn_id: Option<&str>,
    person: &str,
    first: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO state_draft (draft_id, entry_id, version, value, sha256, bytes, source, \
         turn_id, person_id, first_record) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(draft_id)
    .bind(entry_id)
    .bind(version)
    .bind(value.spelling())
    .bind(value.sha256())
    .bind(value.spelling().len() as i32)
    .bind(source.word())
    .bind(turn_id)
    .bind(person)
    .bind(first)
    .execute(&mut **tx)
    .await
    .map(|_| ())
}

/// Whether an insert met the named one-row-per-version constraint: two
/// writes over the same head, the later stale.
pub(crate) fn met(result: &Result<(), sqlx::Error>, constraint: &str) -> bool {
    matches!(result, Err(sqlx::Error::Database(e)) if e.constraint() == Some(constraint))
}

impl Store {
    /// **The agent's live entries**, each its newest version, in the order
    /// first declared.
    pub async fn state_entries(&self, agent: &AgentId) -> anyhow::Result<Vec<Entry>> {
        let rows = sqlx::query(LIVE)
            .bind(agent.as_str())
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(entry_of).collect()
    }

    /// **Whether the agent declares any live entry**, read without listing
    /// them (the ring page's link to the entries' wide view, the Planner's
    /// review of #454).
    pub async fn state_entries_exist(&self, agent: &AgentId) -> anyhow::Result<bool> {
        let (any,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM (SELECT DISTINCT ON (entry_id) retired \
             FROM state_entry WHERE agent_id = $1 ORDER BY entry_id, version DESC) e \
             WHERE NOT e.retired)",
        )
        .bind(agent.as_str())
        .fetch_one(&self.pool)
        .await?;
        Ok(any)
    }

    /// **How many live entries the agent declares**, read without listing
    /// them (the agent page's whole database, act 3b).
    pub async fn state_entries_count(&self, agent: &AgentId) -> anyhow::Result<i64> {
        let (count,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM (SELECT DISTINCT ON (entry_id) retired \
             FROM state_entry WHERE agent_id = $1 ORDER BY entry_id, version DESC) e \
             WHERE NOT e.retired",
        )
        .bind(agent.as_str())
        .fetch_one(&self.pool)
        .await?;
        Ok(count)
    }

    /// **The newest draft of each entry named**, by its entry, in one read:
    /// an entry with no draft is absent.
    pub async fn state_draft_heads(
        &self,
        entry_ids: &[String],
    ) -> anyhow::Result<std::collections::HashMap<String, Draft>> {
        let rows = sqlx::query(
            "SELECT DISTINCT ON (entry_id) entry_id, version, value, sha256, bytes, source, \
             turn_id, person_id, saved_at FROM state_draft WHERE entry_id = ANY($1) \
             ORDER BY entry_id, version DESC",
        )
        .bind(entry_ids)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|r| Ok((r.try_get::<String, _>("entry_id")?, draft_of(r)?)))
            .collect()
    }

    /// **An entry's newest draft**, or none.
    pub async fn state_draft_head(&self, entry_id: &str) -> anyhow::Result<Option<Draft>> {
        let row = sqlx::query(
            "SELECT version, value, sha256, bytes, source, turn_id, person_id, saved_at \
             FROM state_draft WHERE entry_id = $1 ORDER BY version DESC LIMIT 1",
        )
        .bind(entry_id)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(draft_of).transpose()
    }

    /// **An entry's newest `most` drafts**, newest first: the box's head
    /// with its value, and its older versions by digest and length alone,
    /// each `value` empty (CodeRabbit on #416), since the page lists them and
    /// draws no value of theirs; [`Store::state_draft_version`] reads one's
    /// value where a difference needs it.
    pub async fn state_drafts(&self, entry_id: &str, most: i64) -> anyhow::Result<Vec<Draft>> {
        let rows = sqlx::query(
            "SELECT version, CASE WHEN version = max(version) OVER () THEN value ELSE '' END \
             AS value, sha256, bytes, source, turn_id, person_id, saved_at \
             FROM (SELECT * FROM state_draft WHERE entry_id = $1 \
                   ORDER BY version DESC LIMIT $2) newest ORDER BY version DESC",
        )
        .bind(entry_id)
        .bind(most)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(draft_of).collect()
    }

    /// **One version of an entry's draft**, or none: what a diff reads.
    pub async fn state_draft_version(
        &self,
        entry_id: &str,
        version: i64,
    ) -> anyhow::Result<Option<Draft>> {
        let row = sqlx::query(
            "SELECT version, value, sha256, bytes, source, turn_id, person_id, saved_at \
             FROM state_draft WHERE entry_id = $1 AND version = $2",
        )
        .bind(entry_id)
        .bind(version)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(draft_of).transpose()
    }

    /// **The agent's held changes not acted on, on its live entries**,
    /// oldest first. A retired entry's held change stays in the store as
    /// its history, and is never offered, said, or a reason to refuse the
    /// seed, since no page can act on it (CodeRabbit on #416).
    pub async fn state_held_open(&self, agent: &AgentId) -> anyhow::Result<Vec<Held>> {
        let rows = sqlx::query(
            "SELECT h.held_id, h.entry_id, h.base, h.head_then, h.value, h.sha256, h.bytes, \
             h.turn_id, t.sequence AS turn_sequence, h.made_at FROM state_held h \
             JOIN claude_turn t ON t.turn_id = h.turn_id WHERE h.agent_id = $1 \
             AND NOT EXISTS (SELECT 1 FROM state_held_act a WHERE a.held_id = h.held_id) \
             AND NOT (SELECT e.retired FROM state_entry e WHERE e.entry_id = h.entry_id \
                      ORDER BY e.version DESC LIMIT 1) \
             ORDER BY h.made_at, h.held_id",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|row| Held {
                held_id: row.get("held_id"),
                entry_id: row.get("entry_id"),
                base: row.get("base"),
                head_then: row.get("head_then"),
                value: row.get("value"),
                sha256: row.get("sha256"),
                bytes: row.get("bytes"),
                turn_id: row.get("turn_id"),
                turn_sequence: row.get("turn_sequence"),
                made_at: row.get("made_at"),
            })
            .collect())
    }

    /// **A person's state write's first record**, written before the write
    /// (Spec 2.13): the person by their session, the target the row's
    /// identity, the action named. Never a value.
    pub async fn state_first(
        &self,
        person: &str,
        target: Target<'_>,
        action: &str,
    ) -> anyhow::Result<String> {
        let principal = Principal::Person {
            person_id: person,
            method: PersonMethod::Session,
        };
        self.audit_first(principal, target, action).await
    }

    /// **A person declares an entry** under the identity `entry_id` minted
    /// for it, after its first record ([`DECLARE`]): the key 1 to 255
    /// bytes, the sentence 1 to 500 bytes on one line, under the state
    /// lock no live entry of the agent with the key and fewer than
    /// [`ENTRIES_MOST`] live.
    #[allow(clippy::too_many_arguments)]
    pub async fn declare_state_entry(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        entry_id: &str,
        key: &str,
        sentence: &str,
        shape: Shape,
        first: &str,
    ) -> anyhow::Result<Wrote> {
        state_value::check_key(key).map_err(anyhow::Error::msg)?;
        check_sentence(sentence)?;
        let mut tx = shared_hold(self).await?;
        if !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(Wrote::AuthorityGone);
        }
        lock_state(&mut tx, agent).await?;
        let live = sqlx::query(LIVE)
            .bind(agent.as_str())
            .fetch_all(&mut *tx)
            .await?;
        if live.iter().any(|row| row.get::<String, _>("key") == key) {
            tx.rollback().await?;
            return Ok(Wrote::KeyTaken);
        }
        if live.len() >= ENTRIES_MOST {
            tx.rollback().await?;
            return Ok(Wrote::Full);
        }
        sqlx::query(
            "INSERT INTO state_entry (entry_id, agent_id, version, key, sentence, shape, \
             retired, person_id, first_record) VALUES ($1, $2, 1, $3, $4, $5, false, $6, $7)",
        )
        .bind(entry_id)
        .bind(agent.as_str())
        .bind(key)
        .bind(sentence)
        .bind(shape.word())
        .bind(person)
        .bind(first)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, DECLARE, self, first).await?;
        Ok(Wrote::Done(1))
    }

    /// **A person revises a live entry's sentence or shape**, over the
    /// version `read`, after its first record ([`REVISE`]), or **retires
    /// it** where `retire` holds ([`RETIRE`]), its sentence and shape
    /// kept. The key is the entry's in every version. A shape changed
    /// leaves the drafts as they stand; the page marks a head not of the
    /// shape, and a seed is not offered while one stands.
    #[allow(clippy::too_many_arguments)]
    pub async fn revise_state_entry(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        entry_id: &str,
        read: i64,
        change: Revision<'_>,
        first: &str,
    ) -> anyhow::Result<Wrote> {
        if let Revision::Revise { sentence, .. } = change {
            check_sentence(sentence)?;
        }
        let mut tx = shared_hold(self).await?;
        if !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(Wrote::AuthorityGone);
        }
        lock_state(&mut tx, agent).await?;
        let (head, retired) = match entry_head_in(&mut tx, agent, entry_id).await? {
            Some(found) => found,
            None => {
                tx.rollback().await?;
                return Ok(Wrote::Unknown);
            }
        };
        if retired {
            tx.rollback().await?;
            return Ok(Wrote::Unknown);
        }
        if head.version != read {
            tx.rollback().await?;
            return Ok(Wrote::Stale(head.version));
        }
        let (sentence, shape, retire, action) = match change {
            Revision::Revise { sentence, shape } => {
                if sentence == head.sentence && shape == head.shape {
                    tx.rollback().await?;
                    return Ok(Wrote::Unchanged);
                }
                (sentence, shape, false, REVISE)
            }
            Revision::Retire => (head.sentence.as_str(), head.shape, true, RETIRE),
        };
        let version = head.version + 1;
        sqlx::query(
            "INSERT INTO state_entry (entry_id, agent_id, version, key, sentence, shape, \
             retired, person_id, first_record) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(entry_id)
        .bind(agent.as_str())
        .bind(version)
        .bind(&head.key)
        .bind(sentence)
        .bind(shape.word())
        .bind(retire)
        .bind(person)
        .bind(first)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, action, self, first).await?;
        Ok(Wrote::Done(version))
    }

    /// **A person saves an entry's value** under the identity `draft_id`
    /// minted for it, over the draft version `read` (0 for none), after its
    /// first record ([`DRAFT`]): the entry live, the value of its shape,
    /// the head the one read, a value the same as the head's refused, then
    /// the row as the next version. A save over a moved head answers the
    /// head now, so the page can show the difference and ask the save again
    /// over it.
    #[allow(clippy::too_many_arguments)]
    pub async fn save_state_draft(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        entry_id: &str,
        draft_id: &str,
        value: &Written,
        source: PersonSource,
        read: i64,
        first: &str,
    ) -> anyhow::Result<Wrote> {
        let mut tx = shared_hold(self).await?;
        if !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(Wrote::AuthorityGone);
        }
        lock_state(&mut tx, agent).await?;
        let entry = match entry_head_in(&mut tx, agent, entry_id).await? {
            Some((entry, false)) => entry,
            _ => {
                tx.rollback().await?;
                return Ok(Wrote::Unknown);
            }
        };
        if !entry.shape.fits(value) {
            tx.rollback().await?;
            return Ok(Wrote::Misfit);
        }
        let (head, digest) = draft_head_in(&mut tx, entry_id).await?;
        if head != read {
            tx.rollback().await?;
            return Ok(Wrote::Stale(head));
        }
        if digest.as_deref() == Some(value.sha256().as_str()) {
            tx.rollback().await?;
            return Ok(Wrote::Unchanged);
        }
        let version = head + 1;
        let inserted = insert_draft(
            &mut tx,
            draft_id,
            entry_id,
            version,
            value,
            source.into(),
            None,
            person,
            Some(first),
        )
        .await;
        if met(&inserted, "state_draft_one_row_per_version") {
            tx.rollback().await?;
            return Ok(Wrote::Stale(version));
        }
        inserted?;
        commit_with_outcome(tx, DRAFT, self, first).await?;
        Ok(Wrote::Done(version))
    }

    /// **A person confirms a held change**, over the draft head `read`
    /// that the page's difference showed, after its first record
    /// ([`CONFIRM`], target the held change): the change not acted on, its
    /// entry live, the value of its shape and the head the one read; it
    /// lands under `draft_id` as the next version, source `claude`, naming
    /// its turn and the confirm's record, and the act is written beside it.
    #[allow(clippy::too_many_arguments)]
    pub async fn confirm_state_held(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        held_id: &str,
        read: i64,
        draft_id: &str,
        first: &str,
    ) -> anyhow::Result<Wrote> {
        let mut tx = shared_hold(self).await?;
        if !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(Wrote::AuthorityGone);
        }
        lock_state(&mut tx, agent).await?;
        let Some((entry_id, value, turn_id)) = held_open_in(&mut tx, agent, held_id).await? else {
            tx.rollback().await?;
            return Ok(Wrote::Unknown);
        };
        let entry = match entry_head_in(&mut tx, agent, &entry_id).await? {
            Some((entry, false)) => entry,
            _ => {
                tx.rollback().await?;
                return Ok(Wrote::Unknown);
            }
        };
        let value = state_value::written(&value).map_err(anyhow::Error::msg)?;
        if !entry.shape.fits(&value) {
            tx.rollback().await?;
            return Ok(Wrote::Misfit);
        }
        let (head, _) = draft_head_in(&mut tx, &entry_id).await?;
        if head != read {
            tx.rollback().await?;
            return Ok(Wrote::Stale(head));
        }
        let version = head + 1;
        let inserted = insert_draft(
            &mut tx,
            draft_id,
            &entry_id,
            version,
            &value,
            Source::Claude,
            Some(&turn_id),
            person,
            Some(first),
        )
        .await;
        if met(&inserted, "state_draft_one_row_per_version") {
            tx.rollback().await?;
            return Ok(Wrote::Stale(version));
        }
        inserted?;
        act_on_held(&mut tx, held_id, "confirmed", person, first).await?;
        commit_with_outcome(tx, CONFIRM, self, first).await?;
        Ok(Wrote::Done(version))
    }

    /// **A person discards a held change**, after its first record
    /// ([`DISCARD`], target the held change): the change not acted on and
    /// its entry live under the state lock, as a confirm's, so a retirement
    /// that won the lock leaves it unknown (CodeRabbit on #416); the act
    /// written. Nothing lands.
    pub async fn discard_state_held(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        held_id: &str,
        first: &str,
    ) -> anyhow::Result<Wrote> {
        let mut tx = shared_hold(self).await?;
        if !authority_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(Wrote::AuthorityGone);
        }
        lock_state(&mut tx, agent).await?;
        let Some((entry_id, _, _)) = held_open_in(&mut tx, agent, held_id).await? else {
            tx.rollback().await?;
            return Ok(Wrote::Unknown);
        };
        if !matches!(
            entry_head_in(&mut tx, agent, &entry_id).await?,
            Some((_, false))
        ) {
            tx.rollback().await?;
            return Ok(Wrote::Unknown);
        }
        act_on_held(&mut tx, held_id, "discarded", person, first).await?;
        commit_with_outcome(tx, DISCARD, self, first).await?;
        Ok(Wrote::Done(0))
    }

    /// **A seed's record**, written after its first record and before its
    /// frame (Spec 6.4, 7.5): the prompt's saved version, digest and length,
    /// and each entry sent, in the order sent. Never the prompt or a value.
    pub async fn state_seed_record(
        &self,
        first: &str,
        agent: &AgentId,
        person: &str,
        prompt: (i64, &str, i32),
        entries: &[SeedEntry],
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            entries.len() <= ENTRIES_MOST,
            "a seed sends at most {ENTRIES_MOST} entries"
        );
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO state_seed (first_record, agent_id, person_id, prompt_version, \
             prompt_sha256, prompt_bytes, entries) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person)
        .bind(prompt.0)
        .bind(prompt.1)
        .bind(prompt.2)
        .bind(entries.len() as i32)
        .execute(&mut *tx)
        .await?;
        for (ordinal, e) in entries.iter().enumerate() {
            sqlx::query(
                "INSERT INTO state_seed_entry (first_record, ordinal, entry_id, entry_version, \
                 draft_version, key, sha256, bytes) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(first)
            .bind(ordinal as i32)
            .bind(&e.entry_id)
            .bind(e.entry_version)
            .bind(e.draft_version)
            .bind(&e.key)
            .bind(&e.sha256)
            .bind(e.bytes)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// **The save point a seed's answer published**, kept beside its
    /// record.
    pub async fn state_seed_answered(&self, first: &str, save_point: &str) -> anyhow::Result<()> {
        sqlx::query("INSERT INTO state_seed_answer (first_record, save_point) VALUES ($1, $2)")
            .bind(first)
            .bind(save_point)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

/// **Claude Code's write of one entry, inside the turn's end** (Spec 6.4):
/// under the agent's state lock, the entry live and the value of its shape;
/// made over the head (`base`, the version the turn read, 0 for none), it
/// lands under `draft_id` as the next version, source `claude`, naming the
/// turn and `person`, whose turn it was; made over another, it is held
/// under `held_id` with the head standing now. Never lands otherwise.
#[allow(clippy::too_many_arguments)]
pub async fn from_claude_in(
    tx: &mut Transaction<'_, Postgres>,
    agent: &AgentId,
    entry_id: &str,
    base: i64,
    value: &Written,
    turn_id: &str,
    person: &str,
    draft_id: &str,
    held_id: &str,
) -> anyhow::Result<FromClaude> {
    lock_state(tx, agent).await?;
    let entry = match entry_head_in(tx, agent, entry_id).await? {
        Some((entry, false)) => entry,
        _ => return Ok(FromClaude::Unknown),
    };
    if !entry.shape.fits(value) {
        return Ok(FromClaude::Misfit);
    }
    let (head, _) = draft_head_in(tx, entry_id).await?;
    if head == base {
        insert_draft(
            tx,
            draft_id,
            entry_id,
            head + 1,
            value,
            Source::Claude,
            Some(turn_id),
            person,
            None,
        )
        .await?;
        return Ok(FromClaude::Landed(head + 1));
    }
    sqlx::query(
        "INSERT INTO state_held (held_id, entry_id, agent_id, base, head_then, value, sha256, \
         bytes, turn_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(held_id)
    .bind(entry_id)
    .bind(agent.as_str())
    .bind(base)
    .bind(head)
    .bind(value.spelling())
    .bind(value.sha256())
    .bind(value.spelling().len() as i32)
    .bind(turn_id)
    .execute(&mut **tx)
    .await?;
    Ok(FromClaude::Held(held_id.to_owned()))
}

/// **A revision of an entry**: its sentence and shape changed, or the entry
/// retired.
#[derive(Debug, Clone, Copy)]
pub enum Revision<'a> {
    Revise { sentence: &'a str, shape: Shape },
    Retire,
}

/// An entry's sentence refused, in one sentence.
pub const NOT_A_SENTENCE: &str = "An entry's sentence is 1 to 500 bytes on one line.";

/// **An entry's sentence, checked**: 1 to 500 bytes on one line, the
/// table's own rule, so the page refuses it before any record; and no NUL,
/// which a `TEXT` column cannot hold, so it is refused here rather than by
/// the database (CodeRabbit on #416). No stored row holds one.
pub fn sentence_fits(sentence: &str) -> bool {
    !sentence.is_empty() && sentence.len() <= 500 && !sentence.contains(['\n', '\r', '\0'])
}

/// A sentence, checked: 1 to 500 bytes on one line.
fn check_sentence(sentence: &str) -> anyhow::Result<()> {
    anyhow::ensure!(sentence_fits(sentence), NOT_A_SENTENCE);
    Ok(())
}

/// A held change of the agent not acted on: its entry, value and turn.
async fn held_open_in(
    tx: &mut Transaction<'_, Postgres>,
    agent: &AgentId,
    held_id: &str,
) -> anyhow::Result<Option<(String, String, String)>> {
    let row = sqlx::query(
        "SELECT h.entry_id, h.value, h.turn_id FROM state_held h \
         WHERE h.held_id = $1 AND h.agent_id = $2 \
         AND NOT EXISTS (SELECT 1 FROM state_held_act a WHERE a.held_id = h.held_id)",
    )
    .bind(held_id)
    .bind(agent.as_str())
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|row| (row.get("entry_id"), row.get("value"), row.get("turn_id"))))
}

async fn act_on_held(
    tx: &mut Transaction<'_, Postgres>,
    held_id: &str,
    act: &str,
    person: &str,
    first: &str,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO state_held_act (held_id, act, person_id, first_record) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(held_id)
    .bind(act)
    .bind(person)
    .bind(first)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
