//! conforms: web-a-staged-request-is-carried-out-by-a-persons-click-alone
//!
//! **A request a session staged, for a person to carry out** (Spec 2.17;
//! the operator's ruling of 2026-12-24; migration `0086`). A coding session
//! through the hooks' door stages an install of a saved version, under a
//! loop's name and at a cap, or the removal of a loop by its name; a person
//! carries it out by their own Install or Remove on the agent page, or
//! dismisses it. **One request of an agent and a loop name is open at a
//! time, whatever its kind** (the table's partial unique index), the latest
//! staging replacing the one before. Every request ends exactly once and is
//! kept:
//!
//! - `replaced`, by a later staging of its name, in that staging's write;
//! - `installed` or `removed`, by the listener's outcome write of a try from
//!   it recorded `ok` (`Store::audit_outcome_ending`, the audit's writer);
//! - `dismissed`, by a person's Dismiss; `withdrawn`, by `stage_withdraw`;
//! - `dropped`, by a switch to `column` in its version's write
//!   ([`drop_open_in`]), or by a retirement in its own write, which the
//!   store's trigger does for every writer of the register, the write
//!   naming its first record by [`retiring_in`].
//!
//! Every write here runs in one identity transaction, its `ok` outcome
//! committed with it (`store::commit`).

use chrono::{DateTime, Utc};
use sqlx::{Postgres, Row, Transaction};

use crate::store::Store;
use crate::store::commit::commit_with_outcome;
use crate::store::key::AgentId;

/// A staging's first record's action, the hooks' principal's.
pub const STAGE_ACTION: &str = "loop stage";
/// A withdrawal's.
pub const WITHDRAW_ACTION: &str = "loop withdraw";
/// A person's Dismiss's.
pub const DISMISS_ACTION: &str = "loop dismiss";

/// **A request's identity in its shape**: `lq-` and sixteen hex digits.
pub fn is_request_id(id: &str) -> bool {
    id.len() == 19
        && id.starts_with("lq-")
        && id[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **What a request asks**: an install or a removal, by its word in the
/// store and in a staging's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Install,
    Removal,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Install => "install",
            Kind::Removal => "removal",
        }
    }

    fn of(word: &str) -> anyhow::Result<Kind> {
        match word {
            "install" => Ok(Kind::Install),
            "removal" => Ok(Kind::Removal),
            other => anyhow::bail!("a request's kind the store holds is not known: {other}"),
        }
    }

    /// **The line a person's grant must carry** to carry the request out:
    /// `install-loop` for an install, `remove-loop` for a removal.
    pub fn verb(self) -> &'static str {
        match self {
            Kind::Install => "install-loop",
            Kind::Removal => "remove-loop",
        }
    }
}

/// **A request's end**, as it was written once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct End {
    /// `installed`, `removed`, `dismissed`, `withdrawn`, `replaced` or
    /// `dropped`.
    pub word: String,
    pub at: DateTime<Utc>,
    /// The name of the person whose record ended it, where a person's did.
    pub by: Option<String>,
    /// The request that replaced it.
    pub replaced_by: Option<String>,
}

/// **One request**, as the store holds it, its saved version's number and
/// digest beside it for an install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub request_id: String,
    pub agent_id: String,
    pub kind: Kind,
    pub name: String,
    pub max_decodes: Option<u64>,
    pub loop_id: Option<String>,
    pub version: Option<i32>,
    pub sha256: Option<String>,
    pub person_id: String,
    /// The staging person's name.
    pub person: String,
    pub claimed_session: String,
    pub first_record: String,
    pub staged_at: DateTime<Utc>,
    pub end: Option<End>,
}

impl Request {
    /// **The request said in one line**: its kind, its loop and, for an
    /// install, its cap and version by number and digest.
    pub fn said(&self) -> String {
        match self.kind {
            Kind::Install => format!(
                "an install of the saved version {} ({}, sha256 {}) as the loop {} at max_decodes {}",
                self.version.map(|v| v.to_string()).unwrap_or_default(),
                self.loop_id.as_deref().unwrap_or_default(),
                self.sha256.as_deref().unwrap_or_default(),
                self.name,
                self.max_decodes.map(|c| c.to_string()).unwrap_or_default()
            ),
            Kind::Removal => format!("the removal of the loop {}", self.name),
        }
    }

    /// **Its end said**, with who ended it where a person did.
    pub fn end_said(&self) -> Option<String> {
        let end = self.end.as_ref()?;
        let by = match (&end.replaced_by, &end.by) {
            (Some(next), _) => format!(" by {next}"),
            (None, Some(person)) => format!(" by {person}"),
            (None, None) => String::new(),
        };
        Some(format!(
            "{}{by} at {}",
            end.word,
            end.at.format("%Y-%m-%d %H:%M:%S UTC")
        ))
    }
}

/// **One try asked from a request**: a person's Install or Remove, its
/// first record, who asked it and when, and its outcome, none where it has
/// none yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Try {
    pub first_record: String,
    pub person: String,
    pub asked_at: DateTime<Utc>,
    pub outcome: Option<String>,
    pub outcome_at: Option<DateTime<Utc>>,
}

/// **A staging written**: the new request, and the open request of its
/// name it replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub request_id: String,
    pub replaced: Option<Request>,
}

/// **Why a write refused, its own checks failing in its transaction.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The person is disabled, or their grant ended, since the act's checks.
    AuthorityGone,
    /// The agent holds no live credential.
    AgentGone,
    /// The path holding the agent is not `hooks`, or is force-closed.
    NotHooks,
    /// No saved version of the agent has that identity.
    NoSuchVersion,
    /// No request of that name, or of that identity, is open.
    NotFound,
    /// The open request was staged by another person.
    NotYours,
    /// The request ended already, by this end.
    Ended(String),
}

/// What a staging writes, beside the person's and the session's.
pub struct Stage<'a> {
    pub agent: &'a AgentId,
    pub person: &'a str,
    pub session: &'a str,
    pub kind: Kind,
    pub name: &'a str,
    pub max_decodes: Option<u64>,
    pub loop_id: Option<&'a str>,
    pub first: &'a str,
}

const SELECT: &str = "SELECT r.request_id, r.agent_id, r.kind, r.name, r.max_decodes, r.loop_id, \
     l.version, l.sha256, r.person_id, p.name AS person, r.claimed_session, r.first_record, \
     r.staged_at, r.ended, r.ended_at, r.replaced_by, ep.name AS ended_person \
     FROM loop_request r JOIN person p ON p.person_id = r.person_id \
     LEFT JOIN agent_loop l ON l.loop_id = r.loop_id \
     LEFT JOIN audit ea ON ea.audit_id = r.ended_by \
     LEFT JOIN person ep ON ep.person_id = ea.person_id";

fn request_of(r: &sqlx::postgres::PgRow) -> anyhow::Result<Request> {
    let end = r.get::<Option<String>, _>("ended").map(|word| End {
        word,
        at: r
            .get::<Option<DateTime<Utc>>, _>("ended_at")
            .unwrap_or_default(),
        by: r.get("ended_person"),
        replaced_by: r.get("replaced_by"),
    });
    Ok(Request {
        request_id: r.get("request_id"),
        agent_id: r.get("agent_id"),
        kind: Kind::of(&r.get::<String, _>("kind"))?,
        name: r.get("name"),
        max_decodes: r
            .get::<Option<i32>, _>("max_decodes")
            .map(u64::try_from)
            .transpose()?,
        loop_id: r.get("loop_id"),
        version: r.get("version"),
        sha256: r.get("sha256"),
        person_id: r.get("person_id"),
        person: r.get("person"),
        claimed_session: r.get("claimed_session"),
        first_record: r.get("first_record"),
        staged_at: r.get("staged_at"),
        end,
    })
}

/// **The retirement's first record named in its transaction** (migration
/// `0086`): the store's trigger ends the agent's open requests `dropped`,
/// naming it, where the write leaves the row with no live plane, and
/// refuses a retirement that names none and would leave a request open.
pub async fn retiring_in(conn: &mut sqlx::PgConnection, first: &str) -> anyhow::Result<()> {
    sqlx::query("SELECT set_config('weaver.retiring_record', $1, true)")
        .bind(first)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// **Every open request of the agent ended `dropped`**, in the caller's
/// transaction, naming `first`: a switch to `column` in its version's write.
/// Answers how many it ended.
pub async fn drop_open_in(
    tx: &mut Transaction<'_, Postgres>,
    agent: &AgentId,
    first: &str,
) -> anyhow::Result<u64> {
    Ok(sqlx::query(
        "UPDATE loop_request SET ended = 'dropped', ended_at = clock_timestamp(), ended_by = $2 \
         WHERE agent_id = $1 AND ended IS NULL",
    )
    .bind(agent.as_str())
    .bind(first)
    .execute(&mut **tx)
    .await?
    .rows_affected())
}

/// **Whether the person holds `operator` on the agent**, enabled, in the
/// caller's transaction: what a staging takes, as a save takes it.
async fn operator_in(
    tx: &mut Transaction<'_, Postgres>,
    person: &str,
    agent: &AgentId,
) -> anyhow::Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM role_grant g JOIN person p USING (person_id) \
         WHERE g.person_id = $1 AND g.agent_id = $2 AND g.role = 'operator' \
         AND g.revoked_at IS NULL AND p.enabled)",
    )
    .bind(person)
    .bind(agent.as_str())
    .fetch_one(&mut **tx)
    .await?)
}

/// **The hooks hold the agent, unmarked**, read in the caller's
/// transaction, and the agent stands, its row held against a revocation
/// committing under the write.
async fn hooks_hold_in(
    tx: &mut Transaction<'_, Postgres>,
    agent: &AgentId,
) -> anyhow::Result<Result<(), Refused>> {
    let stands: Option<String> = sqlx::query_scalar(
        "SELECT agent_id FROM agent WHERE agent_id = $1 \
         AND (gate_state = 'live' OR admin_state = 'live') FOR SHARE",
    )
    .bind(agent.as_str())
    .fetch_optional(&mut **tx)
    .await?;
    if stands.is_none() {
        return Ok(Err(Refused::AgentGone));
    }
    let hooks: bool = sqlx::query_scalar(
        "SELECT coalesce((SELECT p.path = 'hooks' AND c.agent_id IS NULL FROM agent_path p \
         LEFT JOIN agent_path_closed c ON c.agent_id = p.agent_id AND c.path_version = p.version \
         WHERE p.agent_id = $1 ORDER BY p.version DESC LIMIT 1), false)",
    )
    .bind(agent.as_str())
    .fetch_one(&mut **tx)
    .await?;
    Ok(if hooks {
        Ok(())
    } else {
        Err(Refused::NotHooks)
    })
}

impl Store {
    /// **One request of the agent by its identity**, open or ended.
    pub async fn loop_request(
        &self,
        agent: &AgentId,
        request: &str,
    ) -> anyhow::Result<Option<Request>> {
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE r.agent_id = $1 AND r.request_id = $2"
        )))
        .bind(agent.as_str())
        .bind(request)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(request_of).transpose()
    }

    /// **The agent's open requests**, oldest first.
    pub async fn open_loop_requests(&self, agent: &AgentId) -> anyhow::Result<Vec<Request>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE r.agent_id = $1 AND r.ended IS NULL ORDER BY r.staged_at, r.request_id"
        )))
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(request_of).collect()
    }

    /// **The agent's requests as a person or a session is shown them**: the
    /// open ones, oldest first, then the `most` latest ended, the latest
    /// first. **Both come of one statement**, so of one moment: a request
    /// that ends as they are read is in one list and never in both, and
    /// none reads the ended ones apart (CodeRabbit's review of #531).
    pub async fn loop_requests_listed(
        &self,
        agent: &AgentId,
        most: i64,
    ) -> anyhow::Result<(Vec<Request>, Vec<Request>)> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE r.agent_id = $1 AND (r.ended IS NULL OR r.request_id IN ( \
               SELECT e.request_id FROM loop_request e \
               WHERE e.agent_id = $1 AND e.ended IS NOT NULL \
               ORDER BY e.ended_at DESC, e.request_id LIMIT $2)) \
             ORDER BY r.ended_at DESC NULLS FIRST, r.staged_at, r.request_id"
        )))
        .bind(agent.as_str())
        .bind(most)
        .fetch_all(&self.pool)
        .await?;
        let all = rows
            .iter()
            .map(request_of)
            .collect::<anyhow::Result<Vec<_>>>()?;
        Ok(all.into_iter().partition(|r| r.end.is_none()))
    }

    /// **The agent's requests that ended after `since`**, in the order they
    /// ended, at most `most`: what `changes` names.
    pub async fn loop_requests_ended_since(
        &self,
        agent: &AgentId,
        since: DateTime<Utc>,
        most: i64,
    ) -> anyhow::Result<Vec<Request>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE r.agent_id = $1 AND r.ended_at > $2 \
             ORDER BY r.ended_at, r.request_id LIMIT $3"
        )))
        .bind(agent.as_str())
        .bind(since)
        .bind(most)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(request_of).collect()
    }

    /// **The open request of the agent's loop `name`**, of either kind.
    pub async fn open_loop_request_named(
        &self,
        agent: &AgentId,
        name: &str,
    ) -> anyhow::Result<Option<Request>> {
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE r.agent_id = $1 AND r.name = $2 AND r.ended IS NULL"
        )))
        .bind(agent.as_str())
        .bind(name)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(request_of).transpose()
    }

    /// **Each try asked from a request**, oldest first: an install's or a
    /// removal's record naming it, who asked it, and its outcome.
    pub async fn loop_request_tries(&self, request: &str) -> anyhow::Result<Vec<Try>> {
        let rows = sqlx::query(
            "SELECT t.first_record, p.name AS person, t.asked_at, o.outcome, o.at AS outcome_at \
             FROM ( \
               SELECT first_record, person_id, asked_at FROM loop_install WHERE request_id = $1 \
               UNION ALL \
               SELECT first_record, person_id, asked_at FROM laid_loop_removal \
               WHERE request_id = $1) t \
             JOIN person p ON p.person_id = t.person_id \
             LEFT JOIN audit o ON o.answers = t.first_record \
             ORDER BY t.asked_at, t.first_record",
        )
        .bind(request)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| Try {
                first_record: r.get("first_record"),
                person: r.get("person"),
                asked_at: r.get("asked_at"),
                outcome: r.get("outcome"),
                outcome_at: r.get("outcome_at"),
            })
            .collect())
    }

    /// **The open requests the person may carry out, counted by agent**
    /// (Spec 2.8): an install request where their live grants on the agent
    /// carry `install-loop`, a removal request where they carry
    /// `remove-loop`.
    pub async fn loop_requests_for(&self, person: &str) -> anyhow::Result<Vec<(String, i64)>> {
        Ok(sqlx::query_as(
            "SELECT r.agent_id, count(*) FROM loop_request r WHERE r.ended IS NULL AND EXISTS ( \
               SELECT 1 FROM role_grant g JOIN role ro ON ro.name = g.role \
               JOIN person p ON p.person_id = g.person_id \
               WHERE g.person_id = $1 AND g.agent_id = r.agent_id AND g.revoked_at IS NULL \
               AND p.enabled AND ro.verbs @> ARRAY[CASE r.kind WHEN 'install' \
                 THEN 'install-loop' ELSE 'remove-loop' END]::TEXT[]) \
             GROUP BY r.agent_id ORDER BY r.agent_id",
        )
        .bind(person)
        .fetch_all(&self.pool)
        .await?)
    }

    /// **The agents where an open request stands that no enabled person
    /// can carry out** (Spec 2.8): no live grant on the agent whose role
    /// carries the line the request's kind takes.
    pub async fn loop_requests_no_one_carries(&self) -> anyhow::Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT r.agent_id FROM loop_request r WHERE r.ended IS NULL AND NOT EXISTS ( \
               SELECT 1 FROM role_grant g JOIN role ro ON ro.name = g.role \
               JOIN person p ON p.person_id = g.person_id \
               WHERE g.agent_id = r.agent_id AND g.revoked_at IS NULL AND p.enabled \
               AND ro.verbs @> ARRAY[CASE r.kind WHEN 'install' \
                 THEN 'install-loop' ELSE 'remove-loop' END]::TEXT[]) \
             ORDER BY r.agent_id",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// **A staging written** (Spec 2.17), after its first record: in one
    /// identity transaction, the person enabled and holding `operator` on
    /// the agent, the agent standing and the hooks holding it unmarked, an
    /// install's version the agent's; then the open request of the name,
    /// whatever its kind, ended `replaced`, and the new one written, with
    /// the `ok` outcome.
    pub async fn stage_loop_request(
        &self,
        stage: &Stage<'_>,
    ) -> anyhow::Result<Result<Staged, Refused>> {
        let mut tx = self.identity_transaction().await?;
        if !crate::store::hooks::enabled_in(&mut tx, stage.person).await?
            || !operator_in(&mut tx, stage.person, stage.agent).await?
        {
            return Ok(Err(Refused::AuthorityGone));
        }
        if let Err(refused) = hooks_hold_in(&mut tx, stage.agent).await? {
            return Ok(Err(refused));
        }
        if let Some(loop_id) = stage.loop_id {
            let saved: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM agent_loop WHERE agent_id = $1 AND loop_id = $2)",
            )
            .bind(stage.agent.as_str())
            .bind(loop_id)
            .fetch_one(&mut *tx)
            .await?;
            if !saved {
                return Ok(Err(Refused::NoSuchVersion));
            }
        }
        let request_id: String = sqlx::query_scalar("SELECT weaver_key('lq')")
            .fetch_one(&mut *tx)
            .await?;
        let open = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE r.agent_id = $1 AND r.name = $2 AND r.ended IS NULL FOR UPDATE OF r"
        )))
        .bind(stage.agent.as_str())
        .bind(stage.name)
        .fetch_optional(&mut *tx)
        .await?;
        let replaced = open.as_ref().map(request_of).transpose()?;
        if let Some(open) = &replaced {
            sqlx::query(
                "UPDATE loop_request SET ended = 'replaced', ended_at = clock_timestamp(), \
                 replaced_by = $2 WHERE request_id = $1",
            )
            .bind(&open.request_id)
            .bind(&request_id)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "INSERT INTO loop_request (request_id, agent_id, kind, name, max_decodes, loop_id, \
             person_id, claimed_session, first_record) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(&request_id)
        .bind(stage.agent.as_str())
        .bind(stage.kind.word())
        .bind(stage.name)
        .bind(stage.max_decodes.map(i32::try_from).transpose()?)
        .bind(stage.loop_id)
        .bind(stage.person)
        .bind(stage.session)
        .bind(stage.first)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, "loop stage", self, stage.first).await?;
        Ok(Ok(Staged {
            request_id,
            replaced,
        }))
    }

    /// **A withdrawal written** (Spec 2.17), after its first record: in one
    /// identity transaction, the person enabled and holding `operator`, the
    /// hooks holding the agent, then the open request of the name ended
    /// `withdrawn` where the person staged it, with the `ok` outcome.
    pub async fn withdraw_loop_request(
        &self,
        agent: &AgentId,
        person: &str,
        name: &str,
        first: &str,
    ) -> anyhow::Result<Result<Request, Refused>> {
        let mut tx = self.identity_transaction().await?;
        if !crate::store::hooks::enabled_in(&mut tx, person).await?
            || !operator_in(&mut tx, person, agent).await?
        {
            return Ok(Err(Refused::AuthorityGone));
        }
        if let Err(refused) = hooks_hold_in(&mut tx, agent).await? {
            return Ok(Err(refused));
        }
        let open = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE r.agent_id = $1 AND r.name = $2 AND r.ended IS NULL FOR UPDATE OF r"
        )))
        .bind(agent.as_str())
        .bind(name)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(open) = open.as_ref().map(request_of).transpose()? else {
            return Ok(Err(Refused::NotFound));
        };
        if open.person_id != person {
            return Ok(Err(Refused::NotYours));
        }
        sqlx::query(
            "UPDATE loop_request SET ended = 'withdrawn', ended_at = clock_timestamp(), \
             ended_by = $2 WHERE request_id = $1",
        )
        .bind(&open.request_id)
        .bind(first)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, "loop withdraw", self, first).await?;
        Ok(Ok(open))
    }

    /// **A person's Dismiss written** (Spec 2.17), after its first record:
    /// in one identity transaction, the session standing, a live grant on
    /// the agent, the request still open, and the grant its kind takes,
    /// unless the person staged it; then the request ended `dismissed`, with
    /// the `ok` outcome.
    pub async fn dismiss_loop_request(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        request: &str,
        first: &str,
    ) -> anyhow::Result<Result<(), Refused>> {
        let mut tx = self.identity_transaction().await?;
        if !crate::store::identity::session_stands(&mut tx, session_id, person).await? {
            return Ok(Err(Refused::AuthorityGone));
        }
        let Some(verbs) = crate::store::access::verbs_granted_in(&mut tx, person, agent).await?
        else {
            return Ok(Err(Refused::AuthorityGone));
        };
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE r.agent_id = $1 AND r.request_id = $2 FOR UPDATE OF r"
        )))
        .bind(agent.as_str())
        .bind(request)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(found) = row.as_ref().map(request_of).transpose()? else {
            return Ok(Err(Refused::NotFound));
        };
        if let Some(said) = found.end_said() {
            return Ok(Err(Refused::Ended(said)));
        }
        if found.person_id != person && !verbs.contains(found.kind.verb()) {
            return Ok(Err(Refused::AuthorityGone));
        }
        sqlx::query(
            "UPDATE loop_request SET ended = 'dismissed', ended_at = clock_timestamp(), \
             ended_by = $2 WHERE request_id = $1",
        )
        .bind(request)
        .bind(first)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, "loop dismiss", self, first).await?;
        Ok(Ok(()))
    }

    /// **The installs and removals of the agent whose outcome was written
    /// after `since`**, or every one where it is none, `ok` alone where
    /// `ok_only`: **the newest `most` of them, oldest first, and whether
    /// older ones were left out**, since the newest are what is laid (the
    /// Planner's review of #531). Each is its kind, loop name, version
    /// and cap (`default` at 8 where a row names neither, as every install
    /// before the contract's version 10 laid), outcome and time. A stored
    /// try, a hooks session's of before the staging among them, reads as it
    /// was saved.
    pub async fn loop_tries(
        &self,
        agent: &AgentId,
        since: Option<DateTime<Utc>>,
        most: i64,
        ok_only: bool,
    ) -> anyhow::Result<(Vec<Tried>, bool)> {
        let rows = sqlx::query(
            "SELECT * FROM ( \
               SELECT 'install' AS kind, coalesce(i.name, 'default') AS name, l.version, \
                 coalesce(i.max_decodes, 8) AS cap, o.outcome, o.at, i.request_id, \
                 i.first_record \
               FROM loop_install i JOIN audit o ON o.answers = i.first_record \
               LEFT JOIN agent_loop l ON l.loop_id = i.loop_id \
               WHERE i.agent_id = $1 \
               UNION ALL \
               SELECT 'removal', r.name, NULL, NULL, o.outcome, o.at, r.request_id, \
                 r.first_record \
               FROM laid_loop_removal r JOIN audit o ON o.answers = r.first_record \
               WHERE r.agent_id = $1) t \
             WHERE ($2::timestamptz IS NULL OR t.at > $2) AND (NOT $4 OR t.outcome = 'ok') \
             ORDER BY t.at DESC, t.first_record DESC LIMIT $3",
        )
        .bind(agent.as_str())
        .bind(since)
        // One past the bound, which says whether older ones stand.
        .bind(most.saturating_add(1))
        .bind(ok_only)
        .fetch_all(&self.pool)
        .await?;
        let most = usize::try_from(most).unwrap_or(0);
        let older = rows.len() > most;
        let tries = rows
            .iter()
            .take(most)
            .rev()
            .map(|r| {
                Ok(Tried {
                    kind: Kind::of(&r.get::<String, _>("kind"))?,
                    name: r.get("name"),
                    version: r.get("version"),
                    cap: r.get("cap"),
                    outcome: r.get("outcome"),
                    at: r.get("at"),
                    request: r.get("request_id"),
                })
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        Ok((tries, older))
    }
}

/// **One install or removal recorded**, as `facts` and `changes` say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tried {
    pub kind: Kind,
    pub name: String,
    /// The saved version's number, for an install.
    pub version: Option<i32>,
    /// The cap, for an install.
    pub cap: Option<i32>,
    pub outcome: String,
    pub at: DateTime<Utc>,
    /// The request it was asked from, if any.
    pub request: Option<String>,
}

impl Tried {
    /// **The try said in one line**: its kind, its loop, an install's
    /// version and cap.
    pub fn said(&self) -> String {
        match self.kind {
            Kind::Install => format!(
                "the install of the loop {}, version {}, max_decodes {}",
                self.name,
                self.version
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "unknown".to_owned()),
                self.cap.map(|c| c.to_string()).unwrap_or_default()
            ),
            Kind::Removal => format!("the removal of the loop {}", self.name),
        }
    }
}
