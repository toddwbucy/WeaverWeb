//! conforms: web-one-path-holds-an-agent-column-or-hooks
//! conforms: web-a-hooks-turns-provenance-is-the-servers-own-listing
//! conforms: web-a-staged-request-is-carried-out-by-a-persons-click-alone
//!
//! **The hooks' rows** (Spec 2.17, migration `0083`): which path holds each
//! agent, `column` or `hooks`, one append-only row per switch; and a hooks
//! turn's provenance, the server's own listing of the agent's folder, one
//! append-only row per listing that differs from the agent's last.
//!
//! A switch is an admin's write on the admin's Claude Code page, and takes
//! `operator` on the agent too: it re-checks the admin's session and grant
//! and the operator grant inside its transaction, checks the version the
//! page read, and commits with its `ok` outcome, as every admin write does
//! (Spec 2.13).

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::claude::asks::ListedFile;
use crate::store::Store;
use crate::store::admin::{Refusal, authorized};
use crate::store::commit::commit_with_outcome;
use crate::store::key::AgentId;

/// The action every switch of the path is audited under.
pub const PATH_ACTION: &str = "agent path";
/// **The action an admin's force-close is audited under** (Spec 2.17; the
/// operator's pick of 2026-12-24), its reason on its row (migration
/// `0085`).
pub const FORCE_CLOSE_ACTION: &str = "agent force close";

/// **Which path holds an agent** (Spec 2.17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    /// Claude Code's column, `weaver-claude`'s runs: an agent with no
    /// switch written is the column's.
    Column,
    /// An outside session, through the hooks' door.
    Hooks,
}

impl Path {
    pub fn word(self) -> &'static str {
        match self {
            Path::Column => "column",
            Path::Hooks => "hooks",
        }
    }

    pub fn of(word: &str) -> Option<Path> {
        match word {
            "column" => Some(Path::Column),
            "hooks" => Some(Path::Hooks),
            _ => None,
        }
    }
}

/// **The path that holds an agent**, as a send, the door and the page read
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathHeld {
    /// The newest row's version, or 0 where none was written: the version a
    /// switch checks it read.
    pub version: i64,
    pub path: Path,
    /// Who switched it and when, none where no switch was written.
    pub set: Option<(String, DateTime<Utc>)>,
    /// **The force-close on this version**, none where none was made: the
    /// folder closed at its top, the column not taking it, and the agent
    /// needing the operator (migration `0085`).
    pub closed: Option<Closed>,
}

/// **An admin's force-close of the version that holds** (Spec 2.17): the
/// word the switch's check refused with, the admin and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closed {
    pub reason: String,
    pub by: String,
    pub at: DateTime<Utc>,
}

/// **Why a force-close was not written.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForceRefusal {
    /// The admin's session or grant is gone, the agent's row, or the
    /// version the page read.
    Admin(Refusal),
    /// The column holds the agent, so the switch is the way.
    NotHooks,
    /// The version that holds is force-closed already.
    Already,
}

/// **Why a switch was not written.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathRefusal {
    /// The admin's session or grant is gone, or the agent's row.
    Admin(Refusal),
    /// The admin holds no live `operator` grant on the agent.
    NotOperator,
    /// The path asked is the one that holds the agent.
    Unchanged,
}

/// **What a listing changed**, from the agent's last listing: the files
/// added, changed and removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Moved {
    pub added: Vec<ListedFile>,
    pub changed: Vec<ListedFile>,
    pub removed: Vec<ListedFile>,
}

impl Moved {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.changed.is_empty() && self.removed.is_empty()
    }
}

/// **The difference between two listings**, by path: a file whose kind,
/// owner, size or digest moved is changed. A cut listing is compared as it
/// stands, so a file past the cut reads as removed and the row says it was
/// cut.
pub fn moved(before: &[ListedFile], now: &[ListedFile]) -> Moved {
    use std::collections::BTreeMap;
    let before: BTreeMap<&str, &ListedFile> = before.iter().map(|f| (f.path.as_str(), f)).collect();
    let now_by: BTreeMap<&str, &ListedFile> = now.iter().map(|f| (f.path.as_str(), f)).collect();
    let mut out = Moved::default();
    for (path, file) in &now_by {
        match before.get(path) {
            None => out.added.push((*file).clone()),
            Some(old) if old != file => out.changed.push((*file).clone()),
            Some(_) => {}
        }
    }
    for (path, file) in &before {
        if !now_by.contains_key(path) {
            out.removed.push((*file).clone());
        }
    }
    out
}

/// **How many rows may follow one that holds the whole listing** before the
/// next holds it again (#510): what a reading of the last listing takes.
pub(crate) const WHOLE_EVERY: usize = 64;

/// **The agent's last listing, and how many rows were written since one held
/// it whole**, none where no hooks turn was recorded. A row holds the whole
/// listing or leaves it empty and holds what moved alone, so the listing is
/// the last whole one with each later row's difference. Every row from before
/// this rule holds its whole listing and is read as it stands.
async fn last_listing(
    conn: &mut sqlx::PgConnection,
    agent: &AgentId,
) -> anyhow::Result<Option<(Vec<ListedFile>, usize)>> {
    use std::collections::BTreeMap;
    let rows = sqlx::query(
        "SELECT listing, added, changed, removed FROM hooks_turn WHERE agent_id = $1 \
         AND turn_id >= (SELECT turn_id FROM hooks_turn WHERE agent_id = $1 \
         AND listing <> '[]'::jsonb ORDER BY turn_id DESC LIMIT 1) ORDER BY turn_id",
    )
    .bind(agent.as_str())
    .fetch_all(conn)
    .await?;
    let files = |row: &sqlx::postgres::PgRow, member: &str| -> anyhow::Result<Vec<ListedFile>> {
        Ok(serde_json::from_value(row.try_get(member)?)?)
    };
    let Some((whole, since)) = rows.split_first() else {
        return Ok(None);
    };
    let by_path = |file: ListedFile| (file.path.clone(), file);
    let mut last: BTreeMap<String, ListedFile> =
        files(whole, "listing")?.into_iter().map(by_path).collect();
    for row in since {
        for file in files(row, "removed")? {
            last.remove(&file.path);
        }
        last.extend(files(row, "added")?.into_iter().map(by_path));
        last.extend(files(row, "changed")?.into_iter().map(by_path));
    }
    Ok(Some((last.into_values().collect(), since.len())))
}

/// **One act on the agent since a session's last ask**, as the audit holds
/// it: the act's action and when its outcome was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Act {
    pub action: String,
    pub at: DateTime<Utc>,
}

/// **The acts `changes` names** (Spec 2.17): the loop's saves, its installs
/// and removals, the agent's loads, the schema's lay, and the state's and
/// tables' installs, each by the action its first record carries.
const MOVED_ACTIONS: &[&str] = &[
    "install-loop",
    "remove-loop",
    "load",
    "lay-schema",
    "install-state",
    "install-tables",
];

impl Store {
    /// **The path that holds an agent**: its newest row's, or the column's
    /// where none stands.
    pub async fn agent_path(&self, agent: &AgentId) -> anyhow::Result<PathHeld> {
        let row = sqlx::query(
            "SELECT p.version, p.path, p.person_id, p.set_at, c.reason, \
             c.person_id AS closed_by, c.closed_at FROM agent_path p \
             LEFT JOIN agent_path_closed c \
             ON c.agent_id = p.agent_id AND c.path_version = p.version \
             WHERE p.agent_id = $1 ORDER BY p.version DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(match row {
            None => PathHeld {
                version: 0,
                path: Path::Column,
                set: None,
                closed: None,
            },
            Some(row) => PathHeld {
                version: row.get("version"),
                path: Path::of(row.get::<String, _>("path").as_str())
                    .ok_or_else(|| anyhow::anyhow!("a path the store holds is not known"))?,
                set: Some((row.get("person_id"), row.get("set_at"))),
                closed: row.get::<Option<String>, _>("reason").map(|reason| Closed {
                    reason,
                    by: row.get("closed_by"),
                    at: row.get("closed_at"),
                }),
            },
        })
    }

    /// **A switch of the agent's path**, after its first record and the
    /// service's answer: refused where the admin's authority or the agent's
    /// row is gone, where the admin holds no `operator` grant on the agent,
    /// stale where a switch was written since `read`, and unchanged where
    /// `path` already holds it. Answers the version written.
    pub async fn agent_path_write(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        agent: &AgentId,
        path: Path,
        read: i64,
    ) -> anyhow::Result<Result<i64, PathRefusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(PathRefusal::Admin(refusal)));
        }
        let stands: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM agent WHERE agent_id = $1 \
             AND (gate_state = 'live' OR admin_state = 'live'))",
        )
        .bind(agent.as_str())
        .fetch_one(&mut *tx)
        .await?;
        if !stands {
            return Ok(Err(PathRefusal::Admin(Refusal::NoSuchAgent)));
        }
        let operator: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM role_grant g JOIN person p USING (person_id) \
             WHERE g.person_id = $1 AND g.agent_id = $2 AND g.role = 'operator' \
             AND g.revoked_at IS NULL AND p.enabled)",
        )
        .bind(admin)
        .bind(agent.as_str())
        .fetch_one(&mut *tx)
        .await?;
        if !operator {
            return Ok(Err(PathRefusal::NotOperator));
        }
        let head = sqlx::query(
            "SELECT version, path FROM agent_path WHERE agent_id = $1 \
             ORDER BY version DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        let (head, held): (i64, String) = match head {
            Some(row) => (row.get("version"), row.get("path")),
            None => (0, Path::Column.word().to_owned()),
        };
        if head != read {
            return Ok(Err(PathRefusal::Admin(Refusal::Stale)));
        }
        if held == path.word() {
            return Ok(Err(PathRefusal::Unchanged));
        }
        let version = head + 1;
        sqlx::query(
            "INSERT INTO agent_path (agent_id, version, path, person_id, first_record) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(agent.as_str())
        .bind(version)
        .bind(path.word())
        .bind(admin)
        .bind(first)
        .execute(&mut *tx)
        .await?;
        // **The agent leaving the hooks drops what a session staged** (Spec
        // 2.17): every open request of the agent ends `dropped` in this
        // version's write, so no request outlives the path that staged it.
        if path == Path::Column {
            crate::store::loop_request::drop_open_in(&mut tx, agent, first).await?;
        }
        commit_with_outcome(tx, PATH_ACTION, self, first).await?;
        Ok(Ok(version))
    }

    /// **An admin's force-close of the agent's hooks folder** (Spec 2.17),
    /// after its first record and the service's close: refused where the
    /// admin's authority or the agent's row is gone, stale where a switch
    /// was written since `read`, where the column holds the agent, and where
    /// the version that holds is force-closed already. Its row and its `ok`
    /// outcome commit together.
    pub async fn agent_path_force_close(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        agent: &AgentId,
        read: i64,
        reason: &str,
    ) -> anyhow::Result<Result<(), ForceRefusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(ForceRefusal::Admin(refusal)));
        }
        let stands: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM agent WHERE agent_id = $1 \
             AND (gate_state = 'live' OR admin_state = 'live'))",
        )
        .bind(agent.as_str())
        .fetch_one(&mut *tx)
        .await?;
        if !stands {
            return Ok(Err(ForceRefusal::Admin(Refusal::NoSuchAgent)));
        }
        let head = sqlx::query(
            "SELECT p.version, p.path, c.reason FROM agent_path p LEFT JOIN agent_path_closed c \
             ON c.agent_id = p.agent_id AND c.path_version = p.version \
             WHERE p.agent_id = $1 ORDER BY p.version DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        let (version, path, closed): (i64, String, Option<String>) = match head {
            Some(row) => (row.get("version"), row.get("path"), row.get("reason")),
            None => (0, Path::Column.word().to_owned(), None),
        };
        if version != read {
            return Ok(Err(ForceRefusal::Admin(Refusal::Stale)));
        }
        if path != Path::Hooks.word() {
            return Ok(Err(ForceRefusal::NotHooks));
        }
        if closed.is_some() {
            return Ok(Err(ForceRefusal::Already));
        }
        sqlx::query(
            "INSERT INTO agent_path_closed (agent_id, path_version, reason, person_id, \
             first_record) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(agent.as_str())
        .bind(version)
        .bind(reason)
        .bind(admin)
        .bind(first)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, FORCE_CLOSE_ACTION, self, first).await?;
        Ok(Ok(()))
    }

    /// **The standing agents whose folder a switch may have left otherwise
    /// than the path says** (#511): each whose latest switch, by its first
    /// record, has no `ok` outcome, since a stop cut it or it was refused. One
    /// that ended `ok` set the folder before its path was written.
    pub async fn agents_switched(&self) -> anyhow::Result<Vec<AgentId>> {
        let found: Vec<String> = sqlx::query_scalar(
            "SELECT target_id FROM (SELECT DISTINCT ON (r.target_id) r.target_id, r.audit_id \
             FROM audit r JOIN agent a ON a.agent_id = r.target_id \
             AND (a.gate_state = 'live' OR a.admin_state = 'live') \
             WHERE r.target_kind = 'agent' AND r.action = $1 \
             AND r.answers IS NULL AND r.refusal IS NULL \
             ORDER BY r.target_id, r.at DESC, r.audit_id DESC) latest \
             WHERE NOT EXISTS (SELECT 1 FROM audit o WHERE o.answers = latest.audit_id \
             AND o.outcome = 'ok') ORDER BY target_id",
        )
        .bind(PATH_ACTION)
        .fetch_all(&self.pool)
        .await?;
        found
            .iter()
            .map(|id| id.parse().map_err(anyhow::Error::msg))
            .collect()
    }

    /// **Whether a force-close came after the path that holds the agent and
    /// stands with no mark** (#511, Spec 2.17), whatever came of it: the
    /// service may have closed the folder before a stop or a fault took the
    /// mark.
    pub async fn force_close_unmarked(&self, agent: &AgentId) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM (SELECT agent_id, version, set_at FROM agent_path \
             WHERE agent_id = $1 ORDER BY version DESC LIMIT 1) p \
             JOIN audit r ON r.target_kind = 'agent' AND r.target_id = p.agent_id \
             AND r.action = $2 AND r.answers IS NULL AND r.refusal IS NULL \
             AND r.at >= p.set_at \
             WHERE NOT EXISTS (SELECT 1 FROM agent_path_closed c \
             WHERE c.agent_id = p.agent_id AND c.path_version = p.version))",
        )
        .bind(agent.as_str())
        .bind(FORCE_CLOSE_ACTION)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **Whether an agent stands** for the door's pairing: in the register
    /// with a live credential on either plane, so never retired.
    pub async fn agent_stands(&self, agent: &AgentId) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM agent WHERE agent_id = $1 \
             AND (gate_state = 'live' OR admin_state = 'live'))",
        )
        .bind(agent.as_str())
        .fetch_one(&self.pool)
        .await?)
    }

    /// **Whether a person is known and enabled**, for the door's admission.
    pub async fn person_enabled(&self, person: &str) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM person WHERE person_id = $1 AND enabled)",
        )
        .bind(person)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **The agent's last listing**, the whole of it, none where no hooks
    /// turn was recorded.
    pub async fn hooks_last_listing(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<Option<Vec<ListedFile>>> {
        let mut conn = self.pool.acquire().await?;
        let last = last_listing(&mut conn, agent).await?;
        Ok(last.map(|(listing, _)| listing))
    }

    /// **A hooks turn's row**, written where the listing moved anything
    /// since the agent's last: the files added, changed and removed, and
    /// whether the listing was cut. **The whole listing is kept in the
    /// agent's first row and then once in [`WHOLE_EVERY`]** (#510), and left
    /// empty in the others, so a row does not grow with the files that did
    /// not move. Answers the row's identity, none where nothing moved and no
    /// row was written.
    #[allow(clippy::too_many_arguments)]
    pub async fn hooks_turn_record(
        &self,
        agent: &AgentId,
        person: &str,
        session: &str,
        asked: &str,
        first: &str,
        listing: &[ListedFile],
        cut: bool,
    ) -> anyhow::Result<Option<i64>> {
        // **One listing at a time per agent**, so two asks at once never
        // both compare with the same last row and record one change twice.
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtext('hooks_turn'), hashtext($1))")
            .bind(agent.as_str())
            .execute(&mut *tx)
            .await?;
        let last = last_listing(&mut tx, agent).await?;
        let whole = last.as_ref().is_none_or(|(_, since)| *since >= WHOLE_EVERY);
        let (last, _) = last.unwrap_or_default();
        let moved = moved(&last, listing);
        if moved.is_empty() {
            tx.commit().await?;
            return Ok(None);
        }
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO hooks_turn (agent_id, person_id, claimed_session, asked, first_record, \
             cut, added, changed, removed, listing) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING turn_id",
        )
        .bind(agent.as_str())
        .bind(person)
        .bind(session)
        .bind(asked)
        .bind(first)
        .bind(cut)
        .bind(serde_json::to_value(&moved.added)?)
        .bind(serde_json::to_value(&moved.changed)?)
        .bind(serde_json::to_value(&moved.removed)?)
        .bind(serde_json::to_value(if whole { listing } else { &[] })?)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(id))
    }

    /// **When this session last asked of this agent**, before the ask whose
    /// first record is `first`: its latest hooks record's time written
    /// before that record, none where it never asked. An ask that wrote its
    /// first record after this one's is never its "last" (CodeRabbit on
    /// #507), so two asks at once each read the one before them.
    pub async fn hooks_last_asked(
        &self,
        session: &str,
        person: &str,
        agent: &AgentId,
        first: &str,
    ) -> anyhow::Result<Option<DateTime<Utc>>> {
        // **The person's own asks under the claim** (the Planner's review
        // of #507): a session's identifier is a claim, so one person's ask
        // naming another's session never moves that session's baseline.
        Ok(sqlx::query_scalar(
            "SELECT max(at) FROM audit WHERE claimed_session = $1 AND target_id = $2 \
             AND method = 'hooks' AND audit_id <> $3 AND answers IS NULL \
             AND person_id = $4 AND at < (SELECT at FROM audit WHERE audit_id = $3)",
        )
        .bind(session)
        .bind(agent.as_str())
        .bind(first)
        .bind(person)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **The acts on the agent answered since `since`** (Spec 2.17's
    /// `changes`): each first record of [`MOVED_ACTIONS`] or a loop's save,
    /// whose `ok` outcome was written after `since`, in the order they
    /// were answered, at most `most`.
    pub async fn hooks_moved_since(
        &self,
        agent: &AgentId,
        since: DateTime<Utc>,
        most: i64,
    ) -> anyhow::Result<Vec<Act>> {
        // **A loop's save names its loop, not its agent** (CodeRabbit on
        // #507): its first record's target is the version, and the version's
        // row names the agent, so a save is found through it.
        let rows = sqlx::query(
            "SELECT f.action, o.at FROM audit f JOIN audit o ON o.answers = f.audit_id \
             LEFT JOIN agent_loop l ON f.target_kind = 'loop' AND l.loop_id = f.target_id \
             WHERE o.at > $2 AND o.outcome = 'ok' \
             AND ((f.target_kind = 'agent' AND f.target_id = $1 \
                   AND (f.action = ANY($3) OR f.action LIKE 'loop save%')) \
               OR (l.agent_id = $1 AND f.action LIKE 'loop save%')) \
             ORDER BY o.at LIMIT $4",
        )
        .bind(agent.as_str())
        .bind(since)
        .bind(MOVED_ACTIONS)
        .bind(most)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Act {
                action: r.get("action"),
                at: r.get("at"),
            })
            .collect())
    }
}

/// **A loop version saved through the hooks' door**, as its row records
/// it (migration `0084`): the session and the turn as the session claims
/// them, and the file of the agent's folder its text was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HooksLoopSave {
    pub session: String,
    pub turn: i32,
    pub path: String,
}

/// **The last hooks turn whose listing named a file's bytes**: the turn's
/// row, the person's name, the claimed session and when it was listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HooksWrote {
    pub turn_id: i64,
    pub name: String,
    pub session: String,
    pub at: chrono::DateTime<chrono::Utc>,
}

impl Store {
    /// **The hooks' saves among an agent's versions**, by `lp-` identity.
    pub async fn hooks_loop_saves(
        &self,
        agent: &AgentId,
        loop_ids: &[String],
    ) -> anyhow::Result<std::collections::HashMap<String, HooksLoopSave>> {
        let rows = sqlx::query(
            "SELECT loop_id, claimed_session, turn, path FROM hooks_loop_save \
             WHERE agent_id = $1 AND loop_id = ANY($2)",
        )
        .bind(agent.as_str())
        .bind(loop_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.get("loop_id"),
                    HooksLoopSave {
                        session: r.get("claimed_session"),
                        turn: r.get("turn"),
                        path: r.get("path"),
                    },
                )
            })
            .collect())
    }

    /// **The latest hooks turn whose listing named these bytes at `path`**,
    /// added or changed, by the server's own listing (Spec 2.17): what the
    /// loop editor credits with a file's bytes, none where no turn did.
    pub async fn hooks_wrote(
        &self,
        agent: &AgentId,
        path: &str,
        sha256: &str,
    ) -> anyhow::Result<Option<HooksWrote>> {
        let named = serde_json::json!([{ "path": path, "sha256": sha256 }]);
        let row = sqlx::query(
            "SELECT t.turn_id, p.name, t.claimed_session, t.listed_at FROM hooks_turn t \
             JOIN person p ON p.person_id = t.person_id \
             WHERE t.agent_id = $1 AND (t.added @> $2 OR t.changed @> $2) \
             ORDER BY t.turn_id DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .bind(named)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| HooksWrote {
            turn_id: r.get("turn_id"),
            name: r.get("name"),
            session: r.get("claimed_session"),
            at: r.get("listed_at"),
        }))
    }
}

impl Store {
    /// **How many records name `path` with `sha256`** on the agent: draft
    /// saves, Claude Code's turns and hooks turns alike. A writer is found
    /// by the file's content, so where more than one names it the editor
    /// says how many (the Planner's rider of 2026-12-24).
    pub async fn writers_matched(
        &self,
        agent: &AgentId,
        path: &str,
        sha256: &str,
    ) -> anyhow::Result<i64> {
        let named = serde_json::json!([{ "path": path, "sha256": sha256 }]);
        Ok(sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM draft_write \
                     WHERE agent_id = $1 AND path = $2 AND sha256 = $3) \
                  + (SELECT count(*) FROM claude_turn_end e \
                     JOIN claude_turn t ON t.turn_id = e.turn_id \
                     JOIN claude_conversation c ON c.conversation_id = t.conversation_id \
                     WHERE c.agent_id = $1 AND e.files @> $4) \
                  + (SELECT count(*) FROM hooks_turn \
                     WHERE agent_id = $1 AND (added @> $4 OR changed @> $4))",
        )
        .bind(agent.as_str())
        .bind(path)
        .bind(sha256)
        .bind(named)
        .fetch_one(&self.pool)
        .await?)
    }
}

/// **A hooks person known and enabled**, read inside the caller's
/// transaction (Spec 2.17): what stands in for a session's check where a
/// person asks through the hooks' door, so a disable committed after the
/// door's own read refuses the write rather than landing beneath it.
pub async fn enabled_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    person_id: &str,
) -> anyhow::Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM person WHERE person_id = $1 AND enabled)")
            .bind(person_id)
            .fetch_one(&mut **tx)
            .await?,
    )
}
