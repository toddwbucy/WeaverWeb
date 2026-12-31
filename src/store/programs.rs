//! **The programs that talk to an agent** (Spec 2.18; the operator's
//! approval of 2026-12-30; migration `0094`): a person's program, with a
//! name, an owner, one agent and a key of its own.
//!
//! conforms: web-a-program-is-its-owners-and-no-more
//!
//! **Its owner's right is read and never copied.** The entry says whose it
//! is, and whether that person may talk to the agent is asked of their
//! grants each time, so a grant that ends takes the program's right with it
//! and no row has to follow.
//!
//! **Each write re-checks its authority inside its own transaction**, under
//! the identity exclusion, as an admin's writes do (Spec 2.13): the session
//! standing, and the person the owner who may still talk to the agent, or,
//! for an end alone, the owner or an admin. **The key leaves once**, in the
//! answer of the write that made it, and the store holds its digest.

use chrono::{DateTime, Utc};
use sqlx::{Postgres, Row, Transaction};

use crate::store::access::verbs_granted_in;
use crate::store::admin::admin_stands;
use crate::store::commit::commit_with_outcome;
use crate::store::identity::{bearer, digest, given_name, hex, name_key, session_stands};
use crate::store::{AgentId, Store};

/// What a program's key begins with, so that a key found in a wrong place
/// can be told for what it is.
pub const KEY_BEGINS: &str = "wwp_";

/// The programs that may stand on one agent.
pub const MOST_ON_AN_AGENT: i64 = 32;

/// The highest day's count that an owner may set, the schema's own bound.
pub const DAY_MOST: i32 = 100_000;

/// The longest name, in characters, the schema's own bound.
pub const NAME_MOST: usize = 64;

/// **A program's entry**, with what its owner's grants say now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub program_id: String,
    pub agent_id: String,
    /// The agent as `box/name`.
    pub agent: String,
    pub name: String,
    pub owner: String,
    pub owner_name: String,
    /// Whether its owner is enabled and may talk to the agent now.
    pub owner_may: bool,
    /// Whether the agent is retired, no credential of it live.
    pub agent_retired: bool,
    pub day_most: i32,
    pub key_made_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub version: i64,
    /// The messages it sent since the day began, in UTC.
    pub today: i64,
    pub last_sent: Option<DateTime<Utc>>,
}

/// **Who asks a write**: a signed-in person, by the session that asks.
#[derive(Debug, Clone, Copy)]
pub struct By<'a> {
    pub session_id: i64,
    pub person: &'a str,
}

/// **Why a write was refused.** Nothing was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The session ended, or the person may not talk to the agent any more,
    /// or for an end is neither its owner nor an admin.
    AuthorityGone,
    /// Another program of that name stands on the agent.
    NameHeld,
    /// As many stand on the agent as may.
    Full,
    /// The entry moved since the page read it.
    Stale,
    /// The program was ended.
    Ended,
}

/// **A key as made**: said once and never stored.
pub struct Key(pub String);

fn new_key() -> Key {
    Key(format!("{KEY_BEGINS}{}", hex(&bearer())))
}

/// **A program's name as given**, trimmed, by the rule of a person's name,
/// and with nothing that breaks a line or turns its direction, since it stands
/// within a line that says who spoke.
pub fn program_name(name: &str) -> Result<String, String> {
    let name =
        given_name(name).map_err(|why| why.replace("a person's name", "a program's name"))?;
    // Unicode's characters that a page draws as nothing (its property
    // `Default_Ignorable_Code_Point`), and those that break a line.
    let unseen = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}'..='\u{1160}'
                | '\u{17b4}'..='\u{17b5}' | '\u{180b}'..='\u{180f}'
                | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
                | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}'
                | '\u{e0000}'..='\u{e0fff}')
    };
    if name.chars().any(unseen) {
        return Err(
            "a program's name holds no line break, control character or other sign that is not seen"
                .to_owned(),
        );
    }
    if name.chars().count() > NAME_MOST {
        return Err(format!(
            "a program's name has at most {NAME_MOST} characters"
        ));
    }
    Ok(name)
}

/// The day's count as given: a whole number within its bounds.
pub fn day_most(given: &str) -> Result<i32, String> {
    given
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|n| (1..=DAY_MOST).contains(n))
        .ok_or_else(|| format!("messages in a day are a whole number from 1 to {DAY_MOST}"))
}

/// An entry's members, its owner's right and its day's count in one read.
const ENTRY: &str = "SELECT g.program_id, g.agent_id, a.box || '/' || a.name AS agent, g.name, \
     g.owner, p.name AS owner_name, g.day_most, g.key_made_at, g.ended_at, g.version, \
     p.enabled AND EXISTS (SELECT 1 FROM role_grant r JOIN role o ON o.name = r.role \
       WHERE r.person_id = g.owner AND r.agent_id = g.agent_id AND r.revoked_at IS NULL \
       AND 'turn' = ANY (o.verbs)) AS owner_may, \
     (a.gate_state <> 'live' AND a.admin_state <> 'live') AS agent_retired, \
     (SELECT count(*) FROM program_message m WHERE m.program_id = g.program_id \
       AND m.sent_at >= date_trunc('day', now(), 'UTC')) AS today, \
     (SELECT max(m.sent_at) FROM program_message m WHERE m.program_id = g.program_id) \
       AS last_sent \
     FROM program g JOIN agent a ON a.agent_id = g.agent_id \
     JOIN person p ON p.person_id = g.owner ";

fn read(r: &sqlx::postgres::PgRow) -> Program {
    Program {
        program_id: r.get("program_id"),
        agent_id: r.get("agent_id"),
        agent: r.get("agent"),
        name: r.get("name"),
        owner: r.get("owner"),
        owner_name: r.get("owner_name"),
        owner_may: r.get("owner_may"),
        agent_retired: r.get("agent_retired"),
        day_most: r.get("day_most"),
        key_made_at: r.get("key_made_at"),
        ended_at: r.get("ended_at"),
        version: r.get("version"),
        today: r.get("today"),
        last_sent: r.get("last_sent"),
    }
}

/// **Whether the person may talk to the agent**, their session standing,
/// read in the write's own transaction.
async fn may_talk(
    tx: &mut Transaction<'_, Postgres>,
    by: By<'_>,
    agent: &AgentId,
) -> anyhow::Result<bool> {
    Ok(session_stands(tx, by.session_id, by.person).await?
        && verbs_granted_in(tx, by.person, agent)
            .await?
            .is_some_and(|verbs| verbs.contains("turn")))
}

/// An entry as a write reads it, its row locked.
struct Held {
    agent: AgentId,
    owner: String,
    ended: bool,
}

async fn held(tx: &mut Transaction<'_, Postgres>, program: &str) -> anyhow::Result<Option<Held>> {
    let row = sqlx::query(
        "SELECT agent_id, owner, ended_at IS NOT NULL AS ended FROM program \
         WHERE program_id = $1 FOR UPDATE",
    )
    .bind(program)
    .fetch_optional(&mut **tx)
    .await?;
    row.map(|r| {
        Ok(Held {
            agent: r
                .get::<String, _>("agent_id")
                .parse()
                .map_err(anyhow::Error::msg)?,
            owner: r.get("owner"),
            ended: r.get("ended"),
        })
    })
    .transpose()
}

impl Store {
    /// **The programs that stand on an agent**, by name.
    pub async fn programs_on(&self, agent: &AgentId) -> anyhow::Result<Vec<Program>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{ENTRY} WHERE g.agent_id = $1 AND g.ended_at IS NULL ORDER BY g.name_key"
        )))
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(read).collect())
    }

    /// **Every program that stands**, by agent and name, for an admin.
    pub async fn standing_programs(&self) -> anyhow::Result<Vec<Program>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{ENTRY} WHERE g.ended_at IS NULL ORDER BY agent, g.name_key"
        )))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(read).collect())
    }

    /// **The person's programs that stand on an agent they may not talk to
    /// now**, by agent and name: its owner may end each, and the agent's own
    /// page is not theirs to open. A retired agent's are left out (Spec 2.8):
    /// no right brings one back, and the grants page lists each to an admin.
    pub async fn programs_without_a_right(&self, person: &str) -> anyhow::Result<Vec<Program>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{ENTRY} WHERE g.ended_at IS NULL AND g.owner = $1 ORDER BY agent, g.name_key"
        )))
        .bind(person)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(read)
            .filter(|p| !p.owner_may && !p.agent_retired)
            .collect())
    }

    /// A program by its identity, ended or not.
    pub async fn program(&self, program: &str) -> anyhow::Result<Option<Program>> {
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{ENTRY} WHERE g.program_id = $1"
        )))
        .bind(program)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.as_ref().map(read))
    }

    /// **A program made**, its maker its owner, answering its key once.
    pub async fn make_program(
        &self,
        by: By<'_>,
        first: &str,
        program: &str,
        agent: &AgentId,
        name: &str,
        day_most: i32,
    ) -> anyhow::Result<Result<Key, Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if !may_talk(&mut tx, by, agent).await? {
            return Ok(Err(Refusal::AuthorityGone));
        }
        // The exclusion orders every making, so both reads hold to the commit.
        let (standing, taken): (i64, bool) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE name_key = $2) > 0 FROM program \
             WHERE agent_id = $1 AND ended_at IS NULL",
        )
        .bind(agent.as_str())
        .bind(name_key(name))
        .fetch_one(&mut *tx)
        .await?;
        if taken {
            return Ok(Err(Refusal::NameHeld));
        }
        if standing >= MOST_ON_AN_AGENT {
            return Ok(Err(Refusal::Full));
        }
        let key = new_key();
        sqlx::query(
            "INSERT INTO program (program_id, agent_id, owner, name, name_key, key_digest, \
             day_most) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(program)
        .bind(agent.as_str())
        .bind(by.person)
        .bind(name)
        .bind(name_key(name))
        .bind(digest(&key.0))
        .bind(day_most)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, "program make", self, first).await?;
        Ok(Ok(key))
    }

    /// **An entry changed by its owner alone**, who may still talk to the
    /// agent, at the version the page read.
    async fn change_program(
        &self,
        by: By<'_>,
        first: &str,
        program: &str,
        version: i64,
        change: Change<'_>,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        let Some(row) = held(&mut tx, program).await? else {
            return Ok(Err(Refusal::Ended));
        };
        if row.owner != by.person || !may_talk(&mut tx, by, &row.agent).await? {
            return Ok(Err(Refusal::AuthorityGone));
        }
        if row.ended {
            return Ok(Err(Refusal::Ended));
        }
        let moved = match change {
            Change::Key(digest) => sqlx::query(
                "UPDATE program SET key_digest = $3, key_made_at = clock_timestamp(), \
                 version = version + 1 WHERE program_id = $1 AND version = $2",
            )
            .bind(program)
            .bind(version)
            .bind(digest),
            Change::DayMost(most) => sqlx::query(
                "UPDATE program SET day_most = $3, version = version + 1 \
                 WHERE program_id = $1 AND version = $2",
            )
            .bind(program)
            .bind(version)
            .bind(most),
        }
        .execute(&mut *tx)
        .await?;
        if moved.rows_affected() != 1 {
            return Ok(Err(Refusal::Stale));
        }
        commit_with_outcome(tx, "program change", self, first).await?;
        Ok(Ok(()))
    }

    /// **A new key**, answered once; the old one ends in the same commit.
    pub async fn renew_program_key(
        &self,
        by: By<'_>,
        first: &str,
        program: &str,
        version: i64,
    ) -> anyhow::Result<Result<Key, Refusal>> {
        let key = new_key();
        let kept = digest(&key.0);
        Ok(self
            .change_program(by, first, program, version, Change::Key(&kept))
            .await?
            .map(|()| key))
    }

    /// The messages a program may send in a day, set by its owner.
    pub async fn set_program_day(
        &self,
        by: By<'_>,
        first: &str,
        program: &str,
        version: i64,
        most: i32,
    ) -> anyhow::Result<Result<(), Refusal>> {
        self.change_program(by, first, program, version, Change::DayMost(most))
            .await
    }

    /// **A program ended**, by its owner or an admin, whatever version the
    /// page read, since an end is never too late. An owner who lost the
    /// right to the agent may still end it.
    pub async fn end_program(
        &self,
        by: By<'_>,
        first: &str,
        program: &str,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        let Some(row) = held(&mut tx, program).await? else {
            return Ok(Err(Refusal::Ended));
        };
        let may = if row.owner == by.person {
            session_stands(&mut tx, by.session_id, by.person).await?
        } else {
            admin_stands(&mut tx, by.session_id, by.person).await?
        };
        if !may {
            return Ok(Err(Refusal::AuthorityGone));
        }
        if row.ended {
            return Ok(Err(Refusal::Ended));
        }
        sqlx::query(
            "UPDATE program SET ended_at = clock_timestamp(), ended_by = $2, \
             version = version + 1 WHERE program_id = $1",
        )
        .bind(program)
        .bind(by.person)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, "program end", self, first).await?;
        Ok(Ok(()))
    }
}

/// What an owner's change moves.
enum Change<'a> {
    Key(&'a str),
    DayMost(i32),
}
