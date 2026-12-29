//! conforms: web-a-loops-text-enters-no-audit-record
//! conforms: web-a-loop-save-against-a-stale-version-refuses
//! conforms: web-a-loop-version-is-never-changed-or-removed
//! conforms: web-the-loop-that-ran-is-the-composer-where-the-tuple-is-written
//!
//! **An agent's loop, versioned** (Spec 6.3, migration `0042`): the wire
//! file a person holding `operator` on the agent saves through the loop
//! page, one row per version, never changed or removed. A save re-checks the
//! person's session and their `operator` grant inside its transaction,
//! under the identity exclusion held shared, and lands only where the
//! version the person read is still the head, its `ok` outcome committed
//! with it, as every person's write does (Spec 2.13).
//!
//! **The text enters no audit record.** The record names the version's
//! `lp-` identity, and its action names the digest and the byte count
//! ([`action`]); the text is the row's alone. The grammar is the agent's
//! side's and is not judged here.

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use sqlx::Row;

use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::commit::commit_with_outcome;
use crate::store::identity::session_stands;
use crate::store::{AgentId, Store};

/// **The most bytes a wire file holds**, the contract's 256 KiB
/// (`weaver-coordinator-loop-contract` section 7), counted after each CRLF is
/// stored as LF.
pub const WIRE_FILE_MOST: usize = 262_144;

/// A stored version, as the page reads it.
#[derive(Debug, Clone)]
pub struct LoopVersion {
    pub loop_id: String,
    pub version: i32,
    pub text: String,
    pub bytes: i32,
    pub sha256: String,
    /// The name of the person who saved it.
    pub saved_by: String,
    pub saved_at: DateTime<Utc>,
}

/// A stored version listed, without its text.
#[derive(Debug, Clone)]
pub struct LoopListed {
    pub loop_id: String,
    pub version: i32,
    pub bytes: i32,
    pub sha256: String,
    /// The name of the person who saved it.
    pub saved_by: String,
    pub saved_at: DateTime<Utc>,
}

/// The text's SHA-256, lowercase hex: the digest the row holds and the
/// schema checks.
pub fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

/// **A save's audit action**: the version's digest and byte count, and
/// never its text (Spec 2.13). The first record, a refusal and the outcome
/// all carry it.
pub fn action(sha256: &str, bytes: usize) -> String {
    format!("loop save sha256 {sha256} bytes {bytes}")
}

/// **A draft's save's audit action** (Spec 7.4): [`action`]'s, and the
/// Claude Code ask that read the draft, by its `ca-` identity, whose row
/// names the draft's path. Never the text.
pub fn draft_action(sha256: &str, bytes: usize, ask_id: &str) -> String {
    format!("{} from the draft read by {ask_id}", action(sha256, bytes))
}

/// **A draft's save refused before the draft is read**: its digest is not
/// yet known, so the action names the kind of save alone.
pub const DRAFT_REFUSED_ACTION: &str = "loop save from a draft";

/// **Which loop a `composer` names, by allow-list** (Spec 2.12): the
/// member the register row keeps as `loop_ran`. One reading for both the
/// live load event's `composer` and a `show` answer's `load.composer`, which
/// carry the same three members (`binary`, `file`, `sha256`; the dated copy
/// `src/declaration/reported-5ec7ecf8.md`). A `composer` holding `file`
/// names the wires by `sha256`, 64 lowercase hex, and only then; one holding
/// no `file` is the compiled loop. Anything else, an absent `composer`, one
/// not an object, a `binary` not a string, or a `file` with no digest of
/// that shape, names no loop this page reads: `None`.
pub fn loop_ran_of(composer: Option<&serde_json::Value>) -> Option<String> {
    let composer = composer?.as_object()?;
    composer.get("binary")?.as_str()?;
    match composer.get("file") {
        None => Some("compiled".to_owned()),
        Some(file) => {
            file.as_str()?;
            let sha256 = composer.get("sha256")?.as_str()?;
            (sha256.len() == 64
                && sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
            .then(|| sha256.to_owned())
        }
    }
}

/// **Who a save is checked as**, inside its transaction.
#[derive(Clone, Copy)]
pub(crate) enum Saver<'a> {
    /// A person's browser session, by its row.
    Session(i64),
    /// A person through the hooks' door, with what the save records.
    Hooks(&'a HooksSave<'a>),
}

/// **What a hooks save records beside its version** (Spec 2.17): the
/// claimed session, the turn it claims to fall in and the file of the
/// agent's folder its text was read from.
pub struct HooksSave<'a> {
    pub session: &'a str,
    pub turn: i32,
    pub path: &'a str,
}

/// How a save ended, where the store answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    /// The version, at the head's number plus one.
    Done { version: i32 },
    /// The session or the `operator` grant ended before the write.
    AuthorityGone,
    /// The version read is no longer the head.
    Stale,
}

impl Store {
    /// **A save's first record**, written before the save (Spec 2.13): the
    /// person by their session, the target the version's `lp-` identity
    /// minted for it, the action [`action`]'s, so the record holds the
    /// digest and the byte count of `text` and never `text`.
    pub async fn loop_save_first(
        &self,
        person: &str,
        loop_id: &str,
        text: &str,
    ) -> anyhow::Result<String> {
        self.loop_save_first_as(person, loop_id, &action(&digest(text), text.len()))
            .await
    }

    /// **A save's first record under the action given**: [`action`]'s for
    /// a save of the form, [`draft_action`]'s for a draft's.
    pub async fn loop_save_first_as(
        &self,
        person: &str,
        loop_id: &str,
        said: &str,
    ) -> anyhow::Result<String> {
        let principal = Principal::Person {
            person_id: person,
            method: PersonMethod::Session,
        };
        self.audit_first(principal, Target::Loop(loop_id), said)
            .await
    }

    /// **The agent's head**, its latest version, or none where none is
    /// saved.
    pub async fn loop_head(&self, agent: &AgentId) -> anyhow::Result<Option<LoopVersion>> {
        let row = sqlx::query(
            "SELECT l.loop_id, l.version, l.text, l.bytes, l.sha256, p.name AS saved_by, \
             l.saved_at FROM agent_loop l JOIN person p ON p.person_id = l.saved_by \
             WHERE l.agent_id = $1 ORDER BY l.version DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| LoopVersion {
            loop_id: r.get("loop_id"),
            version: r.get("version"),
            text: r.get("text"),
            bytes: r.get("bytes"),
            sha256: r.get("sha256"),
            saved_by: r.get("saved_by"),
            saved_at: r.get("saved_at"),
        }))
    }

    /// **The agent's newest versions, newest first, at most `most`**, each
    /// without its text (Spec 6.5, act c): what the cycle page's loop editor
    /// lists, with who saved each and when.
    pub async fn loop_versions(
        &self,
        agent: &AgentId,
        most: i64,
    ) -> anyhow::Result<Vec<LoopListed>> {
        let rows = sqlx::query(
            "SELECT l.loop_id, l.version, l.bytes, l.sha256, p.name AS saved_by, l.saved_at \
             FROM agent_loop l JOIN person p ON p.person_id = l.saved_by \
             WHERE l.agent_id = $1 ORDER BY l.version DESC LIMIT $2",
        )
        .bind(agent.as_str())
        .bind(most)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| LoopListed {
                loop_id: r.get("loop_id"),
                version: r.get("version"),
                bytes: r.get("bytes"),
                sha256: r.get("sha256"),
                saved_by: r.get("saved_by"),
                saved_at: r.get("saved_at"),
            })
            .collect())
    }

    /// **One saved version of the agent's**, by its `lp-` identity, or none
    /// where the agent saved no version of that identity: what an install
    /// takes (Spec 7.4).
    pub async fn loop_version(
        &self,
        agent: &AgentId,
        loop_id: &str,
    ) -> anyhow::Result<Option<LoopVersion>> {
        let row = sqlx::query(
            "SELECT l.loop_id, l.version, l.text, l.bytes, l.sha256, p.name AS saved_by, \
             l.saved_at FROM agent_loop l JOIN person p ON p.person_id = l.saved_by \
             WHERE l.agent_id = $1 AND l.loop_id = $2",
        )
        .bind(agent.as_str())
        .bind(loop_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| LoopVersion {
            loop_id: r.get("loop_id"),
            version: r.get("version"),
            text: r.get("text"),
            bytes: r.get("bytes"),
            sha256: r.get("sha256"),
            saved_by: r.get("saved_by"),
            saved_at: r.get("saved_at"),
        }))
    }

    /// **The latest version of the agent's that has the digest**, or none:
    /// which saved version a load's digest names.
    pub async fn loop_version_of(
        &self,
        agent: &AgentId,
        sha256: &str,
    ) -> anyhow::Result<Option<i32>> {
        Ok(sqlx::query_scalar(
            "SELECT max(version) FROM agent_loop WHERE agent_id = $1 AND sha256 = $2",
        )
        .bind(agent.as_str())
        .bind(sha256)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **Which loop ran at the agent's last load** (Spec 2.12, migration
    /// `0043`): `compiled` or the wire file's digest, with the load event's
    /// date; the member none and its date set where the last load event
    /// named no loop the page reads; both none where no load event landed.
    pub async fn loop_ran(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<(Option<String>, Option<DateTime<Utc>>)> {
        let row = sqlx::query("SELECT loop_ran, loop_ran_at FROM agent WHERE agent_id = $1")
            .bind(agent.as_str())
            .fetch_optional(&self.pool)
            .await?;
        Ok(row
            .map(|r| (r.get("loop_ran"), r.get("loop_ran_at")))
            .unwrap_or((None, None)))
    }

    /// **A person's save** of a text the surface checked, at the version
    /// they read (0 where none was saved): in one transaction under the
    /// identity exclusion held shared, the session and the `operator` grant
    /// re-checked, then the version inserted at the head's number plus one
    /// only where the head is still the one read. Two saves of one head
    /// both reach the insert, and the second meets the first's row at the
    /// unique version and inserts nothing, so it is stale too.
    #[allow(clippy::too_many_arguments)]
    pub async fn save_loop(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        read: i32,
        loop_id: &str,
        text: &str,
        first: &str,
    ) -> anyhow::Result<Saved> {
        self.save_version(
            Saver::Session(session_id),
            person,
            agent,
            read,
            loop_id,
            text,
            first,
            None,
        )
        .await
    }

    /// **A loop save through the hooks' door** (Spec 2.17): [`Store::save_loop`]'s
    /// one transaction, the person's enabled flag standing in for a session's
    /// check, and the save's session, turn and path recorded beside the
    /// version (`hooks_loop_save`, migration `0084`) before the commit.
    #[allow(clippy::too_many_arguments)]
    pub async fn save_loop_by_hooks(
        &self,
        hooks: &HooksSave<'_>,
        person: &str,
        agent: &AgentId,
        read: i32,
        loop_id: &str,
        text: &str,
        first: &str,
    ) -> anyhow::Result<Saved> {
        self.save_version(
            Saver::Hooks(hooks),
            person,
            agent,
            read,
            loop_id,
            text,
            first,
            None,
        )
        .await
    }

    /// **A hooks save's first record**, the loop save's own action with the
    /// hooks' principal, so the loop's records read alike whoever saved.
    pub async fn loop_save_first_by_hooks(
        &self,
        person: &str,
        session: &str,
        loop_id: &str,
        text: &str,
    ) -> anyhow::Result<String> {
        let principal = Principal::Hooks {
            person_id: person,
            session,
        };
        self.audit_first(
            principal,
            Target::Loop(loop_id),
            &action(&digest(text), text.len()),
        )
        .await
    }

    /// **The turn a hooks session's save falls in**, as the session claims
    /// it (Spec 2.17): one more than the `turn_ended` asks the audit holds
    /// from that claimed session on that agent, each its first record. The
    /// asks are counted, never the listing's rows, since a turn that
    /// changed nothing writes no row.
    pub async fn hooks_session_turn(&self, agent: &AgentId, session: &str) -> anyhow::Result<i32> {
        let ended: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit WHERE method = 'hooks' AND claimed_session = $1 \
             AND target_kind = 'agent' AND target_id = $2 AND action = 'hooks turn_ended' \
             AND answers IS NULL AND refusal IS NULL",
        )
        .bind(session)
        .bind(agent.as_str())
        .fetch_one(&self.pool)
        .await?;
        Ok(i32::try_from(ended)?.saturating_add(1))
    }

    /// **[`Store::save_loop`]'s one transaction**, and, where `assembly`
    /// names the object versions an assembled file was built from, its
    /// record (`loop_assembly`, migration `0048`) inserted beside the
    /// version before the commit (`src/store/loop_assembly.rs`), so a
    /// record refused fails the save.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn save_version(
        &self,
        by: Saver<'_>,
        person: &str,
        agent: &AgentId,
        read: i32,
        loop_id: &str,
        text: &str,
        first: &str,
        assembly: Option<&[String]>,
    ) -> anyhow::Result<Saved> {
        let mut tx = crate::store::access::shared_hold(self).await?;
        let stands = match by {
            Saver::Session(session_id) => session_stands(&mut tx, session_id, person).await?,
            Saver::Hooks(_) => crate::store::hooks::enabled_in(&mut tx, person).await?,
        };
        let operator: bool = if stands {
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM role_grant WHERE person_id = $1 AND agent_id = $2 \
                 AND role = 'operator' AND revoked_at IS NULL)",
            )
            .bind(person)
            .bind(agent.as_str())
            .fetch_one(&mut *tx)
            .await?
        } else {
            false
        };
        if !operator {
            tx.rollback().await?;
            return Ok(Saved::AuthorityGone);
        }
        // **A version read at the integer's top is stale**: no version
        // follows it, and the sum is never left to the database, which
        // fails it out of range before the head check filters the row.
        let Some(next) = read.checked_add(1) else {
            tx.rollback().await?;
            return Ok(Saved::Stale);
        };
        let bytes = i32::try_from(text.len())?;
        let version: Option<i32> = sqlx::query_scalar(
            "INSERT INTO agent_loop (loop_id, agent_id, version, text, bytes, sha256, saved_by) \
             SELECT $1, $2, $8, $4, $5, $6, $7 \
             WHERE coalesce((SELECT max(version) FROM agent_loop WHERE agent_id = $2), 0) = $3 \
             ON CONFLICT (agent_id, version) DO NOTHING RETURNING version",
        )
        .bind(loop_id)
        .bind(agent.as_str())
        .bind(read)
        .bind(text)
        .bind(bytes)
        .bind(digest(text))
        .bind(person)
        .bind(next)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(version) = version else {
            tx.rollback().await?;
            return Ok(Saved::Stale);
        };
        if let Saver::Hooks(hooks) = by {
            sqlx::query(
                "INSERT INTO hooks_loop_save (loop_id, agent_id, person_id, claimed_session, \
                 turn, path, first_record) VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(loop_id)
            .bind(agent.as_str())
            .bind(person)
            .bind(hooks.session)
            .bind(hooks.turn)
            .bind(hooks.path)
            .bind(first)
            .execute(&mut *tx)
            .await?;
        }
        if let Some(objects) = assembly {
            sqlx::query(
                "INSERT INTO loop_assembly (loop_id, agent_id, sha256, objects) \
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(loop_id)
            .bind(agent.as_str())
            .bind(digest(text))
            .bind(objects)
            .execute(&mut *tx)
            .await?;
        }
        commit_with_outcome(tx, "loop save", self, first).await?;
        Ok(Saved::Done { version })
    }
}
