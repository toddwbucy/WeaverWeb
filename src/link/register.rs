//! conforms: web-one-live-row-per-box-and-name
//! conforms: web-client-credential-stored-as-fingerprint-never-key
//! conforms: web-link-state-is-reset-when-the-listener-starts
//! conforms: web-agent-present-only-when-both-planes-match-one-row
//! conforms: web-one-live-connection-per-credential
//! conforms: web-tuple-is-admins-word-and-never-gate-cons
//!
//! The register of agents (Spec section 2.12) at the store: the reads, the
//! register verbs' writes under section 3.2's version, and the link's
//! writes of what it observed under section 2.12's arrival sequence. The
//! two writers meet at disjoint members of one row, per section 3, and
//! every path that installs or uninstalls a live connection runs under the
//! row's lock, per the module header.

use crate::link::frames::{Plane, Refusal};
use crate::store::{AgentId, Store};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::postgres::PgRow;
use sqlx::{Connection, Row};

/// The channel a revoking transaction notifies on, with the fingerprint as
/// its payload, so a running listener closes the live connection in the
/// revoking act (Spec 8) rather than at the next hello.
pub const REVOCATION_CHANNEL: &str = "weaver_web_credential";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialState {
    Live,
    Revoked,
    /// **Not enrolled** (Spec 2.12, migration `0033`): the gate plane of an
    /// appliance its pairing enrolled, until the loop's install enrolls
    /// gate-con. No fingerprint and no authority; neither live nor revoked.
    None,
}

impl CredentialState {
    fn parse(s: &str) -> anyhow::Result<Self> {
        match s {
            "live" => Ok(Self::Live),
            "revoked" => Ok(Self::Revoked),
            "none" => Ok(Self::None),
            other => anyhow::bail!("not a credential state: {other}"),
        }
    }
}

/// One plane's credential and link state as the row carries them.
#[derive(Debug, Clone, Serialize)]
pub struct Credential {
    /// Absent exactly where the plane is not enrolled (migration `0033`).
    pub fingerprint: Option<String>,
    /// The fingerprint of the authority that signed it (Spec 8), absent
    /// exactly where the plane is not enrolled.
    pub authority: Option<String>,
    pub state: CredentialState,
    pub state_at: DateTime<Utc>,
    pub connected: bool,
    pub link_at: Option<DateTime<Utc>>,
    pub incarnation: Option<i64>,
    pub address: Option<String>,
    pub address_at: Option<DateTime<Utc>>,
}

/// The registered agent of Spec 2.12.
#[derive(Debug, Clone, Serialize)]
pub struct Agent {
    pub agent_id: AgentId,
    pub name: String,
    #[serde(rename = "box")]
    pub r#box: String,
    pub author: Option<String>,
    pub version: i64,
    pub registered_at: DateTime<Utc>,
    pub gate: Credential,
    pub admin: Credential,
    pub tuple: Option<serde_json::Value>,
    pub tuple_at: Option<DateTime<Utc>>,
    pub load_state: Option<String>,
    pub load_state_at: Option<DateTime<Utc>>,
    /// Which source the load state stands on: `show` or `event` (Spec
    /// 2.12). Its date is the load state's.
    pub state_source: Option<String>,
    /// Which source the tuple stands on: `show` or `event` (Spec 2.12),
    /// and so which shape the opaque tuple has. Its date is the tuple's: a
    /// turn's start or close moves the load state and leaves both.
    pub tuple_source: Option<String>,
    /// The ceiling admin-con last declared, with its date (Spec 2.12, 8):
    /// the copy surfaces read, never the authorization input.
    pub ceiling: Option<Vec<String>>,
    pub ceiling_at: Option<DateTime<Utc>>,
    /// The run's constituents as the last `show` named them, by process
    /// id, with that answer's date (Spec 2.12): a fact for the operator and
    /// for the install's one-time containment check, which drives nothing
    /// in admin-con. `None` where the answer named none.
    pub constituents: Option<Vec<i32>>,
    pub constituents_at: Option<DateTime<Utc>>,
    /// The trace door's state, open or closed, with its date (Spec 2.12):
    /// admin-con's word at admission and at every change after. Written by
    /// the act that builds the relay client.
    pub trace_door: Option<bool>,
    pub trace_door_at: Option<DateTime<Utc>>,
    /// **When a `show` answering `in_transition` was seen** (Spec 2.12),
    /// the transition standing beside the last state until an observation
    /// writes a state; none where none stands. Its constituents are
    /// `constituents`.
    pub in_transition_at: Option<DateTime<Utc>>,
    /// **"Paired, setup running"** (Spec 2.12): the row an appliance's
    /// pairing wrote, or whose box it set, until admin-con's service is
    /// first admitted.
    pub setup_running: bool,
}

impl Agent {
    /// **Presence is derived and never stored** (Spec 8): both planes
    /// connected, from credentials on this row.
    pub fn present(&self) -> bool {
        self.gate.connected && self.admin.connected
    }

    /// **"Admin alone"** (Spec 8): the gate plane not enrolled, admin-con's
    /// credential live. Such a row is never present.
    pub fn admin_alone(&self) -> bool {
        self.gate.state == CredentialState::None && self.admin.state == CredentialState::Live
    }

    /// **Retired** (Spec 2.12): no plane's credential is live, and such a row
    /// is never live again.
    pub fn retired(&self) -> bool {
        self.gate.state != CredentialState::Live && self.admin.state != CredentialState::Live
    }

    pub fn credential(&self, plane: Plane) -> &Credential {
        match plane {
            Plane::Gate => &self.gate,
            Plane::Admin => &self.admin,
        }
    }

    /// Which plane a fingerprint is bound to on this row, if either.
    pub fn plane_of(&self, fingerprint: &str) -> Option<Plane> {
        if self.gate.fingerprint.as_deref() == Some(fingerprint) {
            Some(Plane::Gate)
        } else if self.admin.fingerprint.as_deref() == Some(fingerprint) {
            Some(Plane::Admin)
        } else {
            None
        }
    }
}

// A test's lever on the one outcome a verb cannot see: the next commit of
// the named kind is applied and then reported as an error, as a connection
// lost between the commit and its answer would.
#[cfg(test)]
thread_local! {
    pub(crate) static FAIL_AFTER_COMMIT: std::cell::Cell<Option<&'static str>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) fn fail_after_commit(kind: &'static str) -> anyhow::Result<()> {
    let armed = FAIL_AFTER_COMMIT.with(|f| {
        if f.get() == Some(kind) {
            f.set(None);
            true
        } else {
            false
        }
    });
    if armed {
        anyhow::bail!("a test fault lost the commit's answer ({kind})");
    }
    Ok(())
}

/// The authority lock held: dropping it ends the session that holds the
/// advisory lock, which releases it. **A verb that holds it runs its store
/// work on this connection**, so a session PostgreSQL dropped kills the
/// verb's transaction rather than letting the verb continue on the pool
/// while another process holds the lock, and pings it before its file
/// switch.
/// **An admin's session asking a register verb through the server**: the
/// session and its person, re-checked inside the verb's transaction.
#[derive(Clone, Copy)]
pub struct AdminWrite<'a> {
    pub session_id: i64,
    pub person: &'a str,
    /// The act's first audit record, whose `ok` outcome commits with it.
    pub first: &'a str,
    /// The store, for the read-back of a lost commit answer.
    pub store: &'a Store,
    /// When the admin asked ([`crate::surfaces::gate::Session`]'s read): what
    /// was written after it is not undone by the act.
    pub asked: DateTime<Utc>,
}

impl AdminWrite<'_> {
    /// **The act committed with its `ok` outcome** (`store::commit`).
    async fn commit(
        &self,
        tx: sqlx::Transaction<'_, sqlx::Postgres>,
        kind: &'static str,
    ) -> anyhow::Result<()> {
        crate::store::commit::commit_with_outcome(tx, kind, self.store, self.first).await
    }
}

/// **The authority of an admin's register verb no longer stands**: the
/// session, its person or their admin grant went between the request's read
/// and the verb's transaction. Nothing was written.
#[derive(Debug)]
pub struct AuthorityGone;

impl std::fmt::Display for AuthorityGone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the session or the admin grant that authorized this no longer stands"
        )
    }
}

impl std::error::Error for AuthorityGone {}

/// **A credential of the row was issued or revoked since the admin asked**
/// (Spec 2.13, #161): the write stalled, and landing
/// now it would undo the later one. Nothing was written. **Each time that is
/// compared is `clock_timestamp()` at its write**, its locks held: `now()` is
/// its transaction's start, which a wait for those locks leaves behind.
#[derive(Debug)]
pub struct ChangedSince;

impl std::fmt::Display for ChangedSince {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the agent's row changed since this was asked")
    }
}

impl std::error::Error for ChangedSince {}

/// **The agent's row holds no live credential**, read inside an admin's
/// rotation under the row's lock: it was retired since the request
/// resolved it, and a rotation would make it live again. Nothing was
/// written.
#[derive(Debug)]
pub struct Retired;

impl std::fmt::Display for Retired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the agent's row holds no live credential")
    }
}

impl std::error::Error for Retired {}

/// **The plane asked for is revoked already**, read inside an admin's
/// revocation under the row's lock. Nothing was written.
#[derive(Debug)]
pub struct PlaneRevoked;

impl std::fmt::Display for PlaneRevoked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "that plane's credential is revoked already")
    }
}

impl std::error::Error for PlaneRevoked {}

/// **The plane asked for is not enrolled** (Spec 2.12): a revoke or a
/// rotation that names a plane in `none`, refused `not_enrolled`. Nothing
/// was written.
#[derive(Debug)]
pub struct NotEnrolled;

impl NotEnrolled {
    /// The refusal's word, as every answer and record names it.
    pub const REASON: &'static str = "not_enrolled";
}

impl std::fmt::Display for NotEnrolled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "not_enrolled: that plane is not enrolled")
    }
}

impl std::error::Error for NotEnrolled {}

/// **A paired agent is not rotated** (the operator's ruling of 2027-01-01): its
/// appliance made its own keys and cannot take the new ones, so a rotation would
/// cut it off.
#[derive(Debug)]
pub struct Paired;

impl std::fmt::Display for Paired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "a paired agent is not rotated: its appliance cannot take new credentials and would \
             be cut off; to replace them, retire the agent, make its machine again from the \
             appliance file, and pair that as a new agent",
        )
    }
}

impl std::error::Error for Paired {}

async fn paired(conn: &mut sqlx::PgConnection, agent: &AgentId) -> anyhow::Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM agent_setup \
         WHERE agent_id = $1 AND paired_as IS NOT NULL)",
    )
    .bind(agent.as_str())
    .fetch_one(conn)
    .await?)
}

impl AdminWrite<'_> {
    /// The identity exclusion taken shared for the rest of the
    /// transaction, then the admin's authority re-checked under it.
    async fn stands(&self, tx: &mut sqlx::Transaction<'_, sqlx::Postgres>) -> anyhow::Result<()> {
        sqlx::query("SELECT pg_advisory_xact_lock_shared($1)")
            .bind(crate::store::identity::IDENTITY_LOCK_KEY)
            .execute(&mut **tx)
            .await?;
        if !crate::store::admin::admin_stands(tx, self.session_id, self.person).await? {
            return Err(AuthorityGone.into());
        }
        #[cfg(test)]
        crate::store::admin::hold_inside(self.person).await;
        Ok(())
    }
}

/// **Why the loop's install enrolled no gate in its write** (Spec 2.12,
/// 7.4), read under the row's lock. Nothing was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateNotEnrolled {
    /// The gate reads `live` or `revoked`: enrolled once already, and a
    /// gate is enrolled once (a later one is the register verbs' alone).
    NotNone,
    /// The admin plane is not live: the row was revoked or retired since
    /// the asks went over it.
    AdminNotLive,
    /// The session, its person or their `install-loop` grant on the agent
    /// went since the install was asked.
    AuthorityGone,
    /// The admin plane's credential is not the one live when gate-con's
    /// request was asked: the box was paired again since, and the request
    /// came from the box replaced.
    AdminReplaced,
}

impl GateNotEnrolled {
    /// The refusal's word, as the record names it.
    pub fn reason(self) -> &'static str {
        match self {
            GateNotEnrolled::NotNone => "gate_not_none",
            GateNotEnrolled::AdminNotLive => "admin_not_live",
            GateNotEnrolled::AuthorityGone => "authority_gone",
            GateNotEnrolled::AdminReplaced => "admin_replaced",
        }
    }
}

/// **The person whose install enrolls the gate** (Spec 2.13): the session,
/// its person, and the first record of the enrollment's write.
#[derive(Clone, Copy)]
pub struct Enrolling<'a> {
    pub session_id: i64,
    pub person: &'a str,
    pub first: &'a str,
    pub store: &'a Store,
}

pub struct AuthorityLock {
    connection: sqlx::PgConnection,
}

impl AuthorityLock {
    /// The lock's own connection, for the verb's store work.
    pub fn connection(&mut self) -> &mut sqlx::PgConnection {
        &mut self.connection
    }

    /// The session still holds the lock, or the verb aborts naming it.
    /// **The window between this ping and the caller's next step is one
    /// round trip and is accepted**: a session lost inside it cannot be
    /// told from one lost a moment later, and the next verb's lock finds
    /// whatever state the switch left.
    pub async fn ping(&mut self) -> anyhow::Result<()> {
        sqlx::query("SELECT 1")
            .execute(&mut self.connection)
            .await
            .map(|_| ())
            .map_err(|e| {
                anyhow::anyhow!(
                    "the session holding the authority lock was lost ({e}); another verb may hold it now, so this one stops"
                )
            })
    }
}

/// What the link observed and lands on the row (Spec 2.12): the load state
/// and the tuple from the agent's side, a `show` answer (admin's word) or a
/// trace event (the agent's own record), with that source's date.
#[derive(Debug, Clone)]
pub struct Observation {
    pub load_state: Option<String>,
    pub tuple: TupleWrite,
    pub at: DateTime<Utc>,
    /// `show` or `event` (Spec 2.12): which source this observation is.
    pub source: &'static str,
    /// What the observation does to the run's constituents.
    pub constituents: ConstituentsWrite,
    /// What the observation does to a transition standing (Spec 2.12).
    pub transition: TransitionWrite,
}

/// **What an observation does to a transition** (Spec 2.12, 7.2). A `show`
/// answering `in_transition` records one: it claims no state, so the load
/// state, its source and the tuple are kept, and the transition stands
/// beside them with its constituents. **Only a lifecycle state ends one**,
/// a `show` answering `state` or a live load or unload. A turn's start or
/// close moves the load state and keeps the transition: it says where the
/// turn stands, not that the invocation holding the agent ended (a graceful
/// unload waiting for a turn, S3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionWrite {
    Record,
    End,
    Keep,
}

impl TransitionWrite {
    fn as_str(self) -> &'static str {
        match self {
            TransitionWrite::Record => "record",
            TransitionWrite::End => "end",
            TransitionWrite::Keep => "keep",
        }
    }
}

/// What an observation does to the row's constituents (Spec 2.12). **Only
/// a `show` answer names them**, so a trace event keeps the ones the row
/// holds, with their date; a `show` answer writes them, `None` where it
/// named none, which is where no run holds the agent's run lock.
#[derive(Debug, Clone)]
pub enum ConstituentsWrite {
    Write(Option<Vec<i32>>),
    Keep,
}

/// What an observation does to the row's tuple. **A turn's start or close
/// says nothing of the tuple**, so it keeps the one the row holds, with
/// that one's date and source; a `load`, an `unload` or a `show` answer
/// writes it, `None` where the source names none, and its source with it.
#[derive(Debug, Clone)]
pub enum TupleWrite {
    Write(Option<serde_json::Value>),
    Keep,
}

const COLUMNS: &str = "agent_id, name, box, author, version, registered_at, \
    gate_fingerprint, gate_authority, gate_state, gate_state_at, gate_connected, gate_link_at, \
    gate_incarnation, gate_address, gate_address_at, \
    admin_fingerprint, admin_authority, admin_state, admin_state_at, admin_connected, admin_link_at, \
    admin_incarnation, admin_address, admin_address_at, \
    tuple, tuple_at, tuple_source, load_state, load_state_at, state_source, admin_ceiling, \
    admin_ceiling_at, constituents, constituents_at, trace_door, trace_door_at, in_transition_at, \
    setup_running";

fn credential_from_row(row: &PgRow, plane: &str) -> anyhow::Result<Credential> {
    let col = |s: &str| format!("{plane}_{s}");
    Ok(Credential {
        fingerprint: row.try_get(col("fingerprint").as_str())?,
        authority: row.try_get(col("authority").as_str())?,
        state: CredentialState::parse(row.try_get::<String, _>(col("state").as_str())?.as_str())?,
        state_at: row.try_get(col("state_at").as_str())?,
        connected: row.try_get(col("connected").as_str())?,
        link_at: row.try_get(col("link_at").as_str())?,
        incarnation: row.try_get(col("incarnation").as_str())?,
        address: row.try_get(col("address").as_str())?,
        address_at: row.try_get(col("address_at").as_str())?,
    })
}

fn agent_from_row(row: &PgRow) -> anyhow::Result<Agent> {
    let id: String = row.try_get("agent_id")?;
    Ok(Agent {
        agent_id: id.parse().map_err(|e: String| anyhow::anyhow!(e))?,
        name: row.try_get("name")?,
        r#box: row.try_get("box")?,
        author: row.try_get("author")?,
        version: row.try_get("version")?,
        registered_at: row.try_get("registered_at")?,
        gate: credential_from_row(row, "gate")?,
        admin: credential_from_row(row, "admin")?,
        tuple: row.try_get("tuple")?,
        tuple_at: row.try_get("tuple_at")?,
        load_state: row.try_get("load_state")?,
        load_state_at: row.try_get("load_state_at")?,
        state_source: row.try_get("state_source")?,
        tuple_source: row.try_get("tuple_source")?,
        ceiling: row.try_get("admin_ceiling")?,
        ceiling_at: row.try_get("admin_ceiling_at")?,
        constituents: row.try_get("constituents")?,
        constituents_at: row.try_get("constituents_at")?,
        trace_door: row.try_get("trace_door")?,
        trace_door_at: row.try_get("trace_door_at")?,
        in_transition_at: row.try_get("in_transition_at")?,
        setup_running: row.try_get("setup_running")?,
    })
}

fn plane_columns(plane: Plane) -> &'static str {
    plane.as_str()
}

/// **The one audit this file owes sqlx.** Every dynamic SQL string below
/// interpolates exactly two things: a plane's name, which is one of the two
/// static strings `Plane::as_str` answers and never operator input, and the
/// constant column list above. Every value crosses as a bind parameter.
fn audited(sql: String) -> sqlx::AssertSqlSafe<String> {
    sqlx::AssertSqlSafe(sql)
}

/// How long a teardown that is tried again waits for its agent's row.
const RETRY_WAITS: std::time::Duration = std::time::Duration::from_millis(250);

/// The teardown in `tx`, whose caller has set how long it waits for the row.
async fn torn_down(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    agent_id: &AgentId,
    plane: Plane,
    incarnation: i64,
    uninstall: impl FnOnce(bool),
) -> anyhow::Result<bool> {
    let p = plane_columns(plane);
    let (live, at_rest): (Option<i64>, bool) = sqlx::query_as(audited(format!(
        "SELECT {p}_incarnation, \
         coalesce(load_state = 'unloaded' AND in_transition_at IS NULL, false) \
         FROM agent WHERE agent_id = $1 FOR UPDATE"
    )))
    .bind(agent_id.as_str())
    .fetch_one(&mut *tx)
    .await?;
    // The uninstall runs under the lock whatever the row says, so the
    // live map never holds an entry the row no longer names.
    uninstall(at_rest);
    if live != Some(incarnation) {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query(audited(format!(
        "UPDATE agent SET {p}_connected = false, {p}_link_at = now(), {p}_incarnation = NULL \
         WHERE agent_id = $1"
    )))
    .bind(agent_id.as_str())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

impl Store {
    /// One registered agent by identity.
    pub async fn agent(&self, id: &AgentId) -> anyhow::Result<Option<Agent>> {
        let row = sqlx::query(audited(format!(
            "SELECT {COLUMNS} FROM agent WHERE agent_id = $1"
        )))
        .bind(id.as_str())
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(agent_from_row).transpose()
    }

    /// Every registered agent, live or retired, by box and name then by
    /// registration. The Agents surface renders the whole row; presence is
    /// derived on each.
    pub async fn agents(&self) -> anyhow::Result<Vec<Agent>> {
        let rows = sqlx::query(audited(format!(
            "SELECT {COLUMNS} FROM agent ORDER BY box, name, registered_at"
        )))
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(agent_from_row).collect()
    }

    /// The row a fingerprint is bound to, with its plane, live or not. The
    /// hello's lookup (Spec 8), made before any byte of the roster is read.
    pub async fn agent_by_fingerprint(
        &self,
        fingerprint: &str,
    ) -> anyhow::Result<Option<(Agent, Plane)>> {
        let row = sqlx::query(audited(format!(
            "SELECT {COLUMNS} FROM agent WHERE gate_fingerprint = $1 OR admin_fingerprint = $1"
        )))
        .bind(fingerprint)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else { return Ok(None) };
        let agent = agent_from_row(&row)?;
        let plane = agent
            .plane_of(fingerprint)
            .ok_or_else(|| anyhow::anyhow!("a row matched a fingerprint it does not carry"))?;
        Ok(Some((agent, plane)))
    }

    /// Resolve an operator's spelling of an agent: its identity, or
    /// `box/name` for the row holding live credentials under that pair.
    pub async fn resolve_agent(&self, spec: &str) -> anyhow::Result<Agent> {
        if let Ok(id) = spec.parse::<AgentId>() {
            return self
                .agent(&id)
                .await?
                .ok_or_else(|| anyhow::anyhow!("no registered agent {id}"));
        }
        let Some((r#box, name)) = spec.split_once('/') else {
            anyhow::bail!("name the agent as ag-<sixteen hex> or as box/name: {spec}");
        };
        let row = sqlx::query(audited(format!(
            "SELECT {COLUMNS} FROM agent WHERE box = $1 AND name = $2 \
             AND (gate_state = 'live' OR admin_state = 'live')"
        )))
        .bind(r#box)
        .bind(name)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref()
            .map(agent_from_row)
            .transpose()?
            .ok_or_else(|| anyhow::anyhow!("no registered agent with live credentials at {spec}"))
    }

    /// **A new row's identity, minted by the store** through the function
    /// every kind's identity comes from, before the row is written: the
    /// register verbs stage each client config with the identity it will
    /// name before the store commits (Spec 8).
    pub async fn mint_agent_id_on(conn: &mut sqlx::PgConnection) -> anyhow::Result<AgentId> {
        let id: String = sqlx::query_scalar("SELECT weaver_key('ag')")
            .fetch_one(&mut *conn)
            .await?;
        id.parse().map_err(|e: String| anyhow::anyhow!(e))
    }

    /// The same on a given connection, under an identity minted first: a
    /// verb that holds the authority lock runs its store work on the lock's
    /// own session, so a lost session kills the transaction with it.
    // The row's members arrive as the verb holds them: eight arguments,
    // each one a column of the one insert the lock orders.
    /// **`retiring` is the verb's first record**, which a previous row it
    /// retires names as its retirement's (Spec 2.17; migration `0086`), so
    /// that row's open requests a session staged end `dropped` in this
    /// write.
    #[allow(clippy::too_many_arguments)]
    pub async fn register_agent_on(
        conn: &mut sqlx::PgConnection,
        id: &AgentId,
        r#box: &str,
        name: &str,
        author: Option<&str>,
        gate_fingerprint: &str,
        admin_fingerprint: &str,
        authority: &str,
        retiring: Option<&str>,
    ) -> anyhow::Result<(AgentId, Vec<String>)> {
        Self::register_agent_in(
            conn,
            None,
            id,
            r#box,
            name,
            author,
            authority,
            retiring,
            || Ok((gate_fingerprint.to_owned(), admin_fingerprint.to_owned())),
        )
        .await
    }

    /// **The same, asked by an admin through the server** (Spec 2.13):
    /// inside the register's own transaction the identity exclusion is
    /// held shared, from the admin's re-check to the commit, so a
    /// revocation or a disable either commits before the check and is seen,
    /// or waits for the commit. A grant or session gone answers
    /// `AuthorityGone` and nothing is written. **The credentials are minted
    /// only once the re-check passes**: `fingerprints` mints them and
    /// answers the two fingerprints, called inside the transaction after it.
    pub async fn register_agent_by_admin_on(
        conn: &mut sqlx::PgConnection,
        admin: AdminWrite<'_>,
        id: &AgentId,
        r#box: &str,
        name: &str,
        authority: &str,
        fingerprints: impl FnOnce() -> anyhow::Result<(String, String)>,
    ) -> anyhow::Result<(AgentId, Vec<String>)> {
        Self::register_agent_in(
            conn,
            Some(admin),
            id,
            r#box,
            name,
            Some(admin.person),
            authority,
            Some(admin.first),
            fingerprints,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn register_agent_in(
        conn: &mut sqlx::PgConnection,
        admin: Option<AdminWrite<'_>>,
        id: &AgentId,
        r#box: &str,
        name: &str,
        author: Option<&str>,
        authority: &str,
        retiring: Option<&str>,
        fingerprints: impl FnOnce() -> anyhow::Result<(String, String)>,
    ) -> anyhow::Result<(AgentId, Vec<String>)> {
        let mut tx = conn.begin().await?;
        if let Some(admin) = admin {
            admin.stands(&mut tx).await?;
        }
        if let Some(first) = retiring {
            crate::store::loop_request::retiring_in(&mut tx, first).await?;
        }
        // **The retire is ordered on the previous row's version** like every
        // register verb (Spec 8): the live row is read under the lock and
        // the update names the version it read.
        let previous = sqlx::query(
            "SELECT agent_id, version, gate_fingerprint, admin_fingerprint FROM agent \
             WHERE box = $1 AND name = $2 AND (gate_state = 'live' OR admin_state = 'live') \
             FOR UPDATE",
        )
        .bind(r#box)
        .bind(name)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(admin) = admin {
            // **Never over a later register or retirement** of the same box
            // and name, live or retired since. Looked for once the live row
            // is held, or is known to be none: the wait for it may have been
            // for the very write that ended it.
            let moved: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM agent WHERE box = $1 AND name = $2 \
                 AND (gate_state_at > $3 OR admin_state_at > $3))",
            )
            .bind(r#box)
            .bind(name)
            .bind(admin.asked)
            .fetch_one(&mut *tx)
            .await?;
            if moved {
                return Err(ChangedSince.into());
            }
        }
        let (gate_fingerprint, admin_fingerprint) = fingerprints()?;
        let mut retired_fingerprints = Vec::new();
        if let Some(row) = previous {
            let id: String = row.try_get("agent_id")?;
            let version: i64 = row.try_get("version")?;
            let affected = sqlx::query(
                // A gate plane not enrolled stays `none` (Spec 2.12).
                "UPDATE agent SET \
                   gate_state = CASE gate_state WHEN 'none' THEN 'none' ELSE 'revoked' END, \
                   gate_state_at = CASE gate_state WHEN 'none' THEN gate_state_at ELSE clock_timestamp() END, \
                   admin_state = 'revoked', admin_state_at = clock_timestamp(), \
                   gate_link_at = CASE WHEN gate_connected THEN now() ELSE gate_link_at END, \
                   admin_link_at = CASE WHEN admin_connected THEN now() ELSE admin_link_at END, \
                   gate_connected = false, admin_connected = false, \
                   gate_incarnation = NULL, admin_incarnation = NULL, \
                   author = $3, version = version + 1 \
                 WHERE agent_id = $1 AND version = $2",
            )
            .bind(&id)
            .bind(version)
            .bind(author)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if affected != 1 {
                anyhow::bail!("the row {id} moved since it was read at version {version}");
            }
            for col in ["gate_fingerprint", "admin_fingerprint"] {
                if let Some(fp) = row.try_get::<Option<String>, _>(col)? {
                    notify(&mut tx, &fp).await?;
                    retired_fingerprints.push(fp);
                }
            }
        }
        let id = insert_row(
            &mut tx,
            &NewRow {
                agent_id: id,
                name,
                r#box,
                author,
                gate_fingerprint: Some(&gate_fingerprint),
                admin_fingerprint: &admin_fingerprint,
                authority,
                setup_running: false,
            },
        )
        .await?;
        match admin {
            Some(admin) => admin.commit(tx, "register").await?,
            None => {
                tx.commit().await?;
                #[cfg(test)]
                fail_after_commit("register")?;
            }
        }
        Ok((
            id.parse().map_err(|e: String| anyhow::anyhow!(e))?,
            retired_fingerprints,
        ))
    }

    /// **An admin's revocation through the server** (Spec 2.13): one
    /// plane's credential where `plane` names it, or every live plane's
    /// where it is `None`, which retires the agent. Inside the one
    /// transaction the identity exclusion is held shared from the admin's
    /// re-check to the commit, and **the row is read again under its own
    /// lock**: a plane revoked since the request resolved it answers
    /// `PlaneRevoked`, and a row holding no live credential answers
    /// `Retired`, nothing written. Each credential revoked is told to the
    /// running listener, so its live connection closes in this act.
    /// Answers the fingerprints revoked.
    pub async fn revoke_by_admin(
        &self,
        admin: AdminWrite<'_>,
        agent_id: &AgentId,
        plane: Option<Plane>,
    ) -> anyhow::Result<Vec<String>> {
        let mut tx = self.begin().await?;
        admin.stands(&mut tx).await?;
        lock_row(&mut tx, agent_id).await?;
        // **A retirement names its first record** (Spec 2.17; migration
        // `0086`): the agent's open requests end `dropped` in this write.
        crate::store::loop_request::retiring_in(&mut tx, admin.first).await?;
        let row = sqlx::query(
            "SELECT gate_state, admin_state, gate_fingerprint, admin_fingerprint \
             FROM agent WHERE agent_id = $1",
        )
        .bind(agent_id.as_str())
        .fetch_one(&mut *tx)
        .await?;
        let state = |p: Plane| -> anyhow::Result<String> {
            Ok(row.try_get::<String, _>(format!("{}_state", p.as_str()).as_str())?)
        };
        let live = |p: Plane| -> anyhow::Result<bool> { Ok(state(p)? == "live") };
        let planes: Vec<Plane> = match plane {
            Some(plane) if live(plane)? => vec![plane],
            Some(plane) if state(plane)? == "none" => return Err(NotEnrolled.into()),
            Some(_) => return Err(PlaneRevoked.into()),
            None => {
                let mut planes = Vec::new();
                for p in [Plane::Gate, Plane::Admin] {
                    if live(p)? {
                        planes.push(p);
                    }
                }
                if planes.is_empty() {
                    return Err(Retired.into());
                }
                planes
            }
        };
        // **Every plane asked revoked in one statement**, the version
        // advanced once for the one authored edit, as the other two-plane
        // writes advance it; each credential is told to the listener after.
        let sets: Vec<String> = planes
            .iter()
            .map(|plane| {
                let p = plane_columns(*plane);
                format!(
                    "{p}_state = 'revoked', {p}_state_at = clock_timestamp(), \
                     {p}_link_at = CASE WHEN {p}_connected THEN now() ELSE {p}_link_at END, \
                     {p}_connected = false, {p}_incarnation = NULL"
                )
            })
            .collect();
        sqlx::query(audited(format!(
            "UPDATE agent SET {}, author = $2, version = version + 1 WHERE agent_id = $1",
            sets.join(", ")
        )))
        .bind(agent_id.as_str())
        .bind(admin.person)
        .execute(&mut *tx)
        .await?;
        let mut revoked = Vec::new();
        for plane in planes {
            let fingerprint: String =
                row.try_get(format!("{}_fingerprint", plane.as_str()).as_str())?;
            notify(&mut tx, &fingerprint).await?;
            revoked.push((plane, fingerprint));
        }
        admin.commit(tx, "agent revoke").await?;
        Ok(revoked
            .into_iter()
            .map(|(_, fingerprint)| fingerprint)
            .collect())
    }

    /// **The same as the host's `revoke`**, its `ok` outcome committed with
    /// it and a lost commit answer read back by that record
    /// (`store::commit`).
    pub async fn revoke_credential_recorded(
        &self,
        agent: &Agent,
        plane: Plane,
        author: Option<&str>,
        first: &str,
    ) -> anyhow::Result<String> {
        self.revoke_credential_in(agent, plane, author, Some(first))
            .await
    }

    async fn revoke_credential_in(
        &self,
        agent: &Agent,
        plane: Plane,
        author: Option<&str>,
        first: Option<&str>,
    ) -> anyhow::Result<String> {
        // **A plane not enrolled is never revoked** (Spec 2.12): there is
        // no credential to end, and `revoked` would claim one.
        let Some(fingerprint) = agent.credential(plane).fingerprint.clone() else {
            return Err(NotEnrolled.into());
        };
        let p = plane_columns(plane);
        let mut tx = self.begin().await?;
        lock_row(&mut tx, &agent.agent_id).await?;
        if let Some(first) = first {
            crate::store::loop_request::retiring_in(&mut tx, first).await?;
        }
        let affected = sqlx::query(audited(format!(
            "UPDATE agent SET \
               {p}_state = 'revoked', {p}_state_at = clock_timestamp(), \
               {p}_link_at = CASE WHEN {p}_connected THEN now() ELSE {p}_link_at END, \
               {p}_connected = false, {p}_incarnation = NULL, \
               author = $3, version = version + 1 \
             WHERE agent_id = $1 AND version = $2"
        )))
        .bind(agent.agent_id.as_str())
        .bind(agent.version)
        .bind(author)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if affected != 1 {
            anyhow::bail!(
                "the row moved since it was read at version {}: read it again",
                agent.version
            );
        }
        notify(&mut tx, &fingerprint).await?;
        match first {
            Some(first) => {
                crate::store::commit::commit_with_outcome(tx, "revoke", self, first).await?
            }
            None => tx.commit().await?,
        }
        Ok(fingerprint)
    }

    /// The same on a given connection: a verb that holds the authority
    /// lock runs its store work on the lock's own session, so a lost session
    /// kills the transaction with it.
    pub async fn rotate_credentials_on(
        conn: &mut sqlx::PgConnection,
        agent: &Agent,
        author: Option<&str>,
        gate_fingerprint: &str,
        admin_fingerprint: &str,
        authority: &str,
    ) -> anyhow::Result<Vec<String>> {
        Self::rotate_credentials_in(conn, None, agent, author, authority, || {
            Ok((gate_fingerprint.to_owned(), admin_fingerprint.to_owned()))
        })
        .await
    }

    /// **The same, asked by an admin through the server**, the identity
    /// exclusion held shared from the admin's re-check to the commit, as
    /// `register_agent_by_admin_on` holds it. **Every fact the request
    /// resolved before the lock is re-checked inside the transaction**: the
    /// row is read again under its own lock, and a row holding no live
    /// credential, retired since the request read it, answers `Retired`
    /// rather than being made live again. The credentials are minted only
    /// once both re-checks pass, by `fingerprints`, and the retired
    /// fingerprints and the version are the row's as read here.
    pub async fn rotate_credentials_by_admin_on(
        conn: &mut sqlx::PgConnection,
        admin: AdminWrite<'_>,
        agent: &Agent,
        authority: &str,
        fingerprints: impl FnOnce() -> anyhow::Result<(String, String)>,
    ) -> anyhow::Result<Vec<String>> {
        Self::rotate_credentials_in(
            conn,
            Some(admin),
            agent,
            Some(admin.person),
            authority,
            fingerprints,
        )
        .await
    }

    /// **Whether an appliance holds the agent's credentials by its pairing**, made
    /// as a new agent or in another's place, and so cannot take a rotation's.
    pub async fn is_paired(&self, agent: &AgentId) -> anyhow::Result<bool> {
        paired(&mut *self.pool.acquire().await?, agent).await
    }

    /// The agents that [`Store::is_paired`] holds of.
    pub async fn paired_agents(&self) -> anyhow::Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT agent_id FROM agent_setup \
             WHERE agent_id IS NOT NULL AND paired_as IS NOT NULL",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    async fn rotate_credentials_in(
        conn: &mut sqlx::PgConnection,
        admin: Option<AdminWrite<'_>>,
        agent: &Agent,
        author: Option<&str>,
        authority: &str,
        fingerprints: impl FnOnce() -> anyhow::Result<(String, String)>,
    ) -> anyhow::Result<Vec<String>> {
        let mut tx = conn.begin().await?;
        if let Some(admin) = admin {
            admin.stands(&mut tx).await?;
        }
        lock_row(&mut tx, &agent.agent_id).await?;
        // **A retired row is never live again, whoever asks** (Spec 2.12):
        // the row is read again under its lock, and one holding no live
        // credential is refused here, for the host's `rotate` as for the
        // web's. The host's recovery of a staged pair is a separate path in
        // `verbs::rotate` and revives nothing.
        let row = sqlx::query(
            "SELECT version, gate_state, admin_state, gate_fingerprint, admin_fingerprint \
             FROM agent WHERE agent_id = $1",
        )
        .bind(agent.agent_id.as_str())
        .fetch_one(&mut *tx)
        .await?;
        let live =
            |col: &str| -> anyhow::Result<bool> { Ok(row.try_get::<String, _>(col)? == "live") };
        if !live("gate_state")? && !live("admin_state")? {
            return Err(Retired.into());
        }
        if paired(&mut tx, &agent.agent_id).await? {
            return Err(Paired.into());
        }
        // **A rotation never enrolls a plane** (Spec 2.12): a row whose gate
        // is not enrolled gains gate-con at the loop's install alone.
        if row.try_get::<String, _>("gate_state")? == "none" {
            return Err(NotEnrolled.into());
        }
        // **An admin's rotation never lands over a later one**, nor over a
        // revocation made since it was asked.
        if let Some(admin) = admin {
            let moved: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM agent WHERE agent_id = $1 \
                 AND (gate_state_at > $2 OR admin_state_at > $2))",
            )
            .bind(agent.agent_id.as_str())
            .bind(admin.asked)
            .fetch_one(&mut *tx)
            .await?;
            if moved {
                return Err(ChangedSince.into());
            }
        }
        // The admin's rotation names the version and fingerprints read
        // here; the host's names the version it read before the lock, a
        // stale edit refused as every register verb refuses one.
        let (version, retired) = if admin.is_some() {
            (
                row.try_get::<i64, _>("version")?,
                vec![
                    row.try_get::<Option<String>, _>("gate_fingerprint")?,
                    row.try_get::<Option<String>, _>("admin_fingerprint")?,
                ],
            )
        } else {
            (
                agent.version,
                vec![
                    agent.gate.fingerprint.clone(),
                    agent.admin.fingerprint.clone(),
                ],
            )
        };
        let retired: Vec<String> = retired.into_iter().flatten().collect();
        let (gate_fingerprint, admin_fingerprint) = fingerprints()?;
        let affected = sqlx::query(
            "UPDATE agent SET \
               gate_fingerprint = $3, gate_state = 'live', gate_state_at = clock_timestamp(), \
               admin_fingerprint = $4, admin_state = 'live', admin_state_at = clock_timestamp(), \
               gate_authority = $6, admin_authority = $6, \
               gate_link_at = CASE WHEN gate_connected THEN now() ELSE gate_link_at END, \
               admin_link_at = CASE WHEN admin_connected THEN now() ELSE admin_link_at END, \
               gate_connected = false, admin_connected = false, \
               gate_incarnation = NULL, admin_incarnation = NULL, \
               author = $5, version = version + 1 \
             WHERE agent_id = $1 AND version = $2",
        )
        .bind(agent.agent_id.as_str())
        .bind(version)
        .bind(&gate_fingerprint)
        .bind(&admin_fingerprint)
        .bind(author)
        .bind(authority)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if affected != 1 {
            anyhow::bail!("the row moved since it was read at version {version}: read it again");
        }
        for fp in &retired {
            notify(&mut tx, fp).await?;
        }
        match admin {
            Some(admin) => admin.commit(tx, "rotate").await?,
            None => {
                tx.commit().await?;
                #[cfg(test)]
                fail_after_commit("rotate")?;
            }
        }
        Ok(retired)
    }

    /// The same on a given connection: a verb that holds the authority
    /// lock runs its store work on the lock's own session, so a lost session
    /// kills the transaction with it.
    pub async fn revoke_every_credential_on(
        conn: &mut sqlx::PgConnection,
        author: Option<&str>,
        retiring: Option<&str>,
    ) -> anyhow::Result<u64> {
        let mut tx = conn.begin().await?;
        if let Some(first) = retiring {
            crate::store::loop_request::retiring_in(&mut tx, first).await?;
        }
        let rows = sqlx::query(
            // A gate plane not enrolled stays `none` (Spec 2.12).
            "UPDATE agent SET \
               gate_state = CASE gate_state WHEN 'none' THEN 'none' ELSE 'revoked' END, \
               gate_state_at = CASE gate_state WHEN 'none' THEN gate_state_at ELSE clock_timestamp() END, \
               admin_state = 'revoked', admin_state_at = clock_timestamp(), \
               gate_link_at = CASE WHEN gate_connected THEN now() ELSE gate_link_at END, \
               admin_link_at = CASE WHEN admin_connected THEN now() ELSE admin_link_at END, \
               gate_connected = false, admin_connected = false, \
               gate_incarnation = NULL, admin_incarnation = NULL, \
               author = $1, version = version + 1 \
             WHERE gate_state = 'live' OR admin_state = 'live' \
             RETURNING gate_fingerprint, admin_fingerprint",
        )
        .bind(author)
        .fetch_all(&mut *tx)
        .await?;
        for row in &rows {
            for col in ["gate_fingerprint", "admin_fingerprint"] {
                if let Some(fp) = row.try_get::<Option<String>, _>(col)? {
                    notify(&mut tx, &fp).await?;
                }
            }
        }
        tx.commit().await?;
        #[cfg(test)]
        fail_after_commit("revoke_every")?;
        Ok(rows.len() as u64)
    }

    /// **The reconciliation that makes a lost lock session harmless rather
    /// than merely unlikely** (Spec 8): after the authority is switched, every
    /// live credential whose recorded authority is not the new one is
    /// revoked, with the listener told, and the count answered, which is
    /// zero unless a registration raced the rotation.
    pub async fn revoke_credentials_not_signed_by_on(
        conn: &mut sqlx::PgConnection,
        authority: &str,
        author: Option<&str>,
        retiring: Option<&str>,
    ) -> anyhow::Result<u64> {
        let mut tx = conn.begin().await?;
        if let Some(first) = retiring {
            crate::store::loop_request::retiring_in(&mut tx, first).await?;
        }
        let mut count = 0u64;
        for plane in ["gate", "admin"] {
            let rows = sqlx::query(audited(format!(
                "UPDATE agent SET \
                   {plane}_state = 'revoked', {plane}_state_at = clock_timestamp(), \
                   {plane}_link_at = CASE WHEN {plane}_connected THEN now() ELSE {plane}_link_at END, \
                   {plane}_connected = false, {plane}_incarnation = NULL, \
                   author = $2, version = version + 1 \
                 WHERE {plane}_state = 'live' AND {plane}_authority <> $1 \
                 RETURNING {plane}_fingerprint AS fingerprint"
            )))
            .bind(authority)
            .bind(author)
            .fetch_all(&mut *tx)
            .await?;
            for row in &rows {
                let fp: String = row.try_get("fingerprint")?;
                notify(&mut tx, &fp).await?;
                count += 1;
            }
        }
        tx.commit().await?;
        Ok(count)
    }

    /// The live fingerprints as they stand, on the given connection: what
    /// a rotation's revocation is about to select, captured so a lost
    /// answer can be read back against that set and not against whatever
    /// is live later.
    pub async fn live_fingerprints_on(
        conn: &mut sqlx::PgConnection,
    ) -> anyhow::Result<Vec<String>> {
        let rows = sqlx::query(
            "SELECT gate_fingerprint, gate_state, admin_fingerprint, admin_state FROM agent \
             WHERE gate_state = 'live' OR admin_state = 'live'",
        )
        .fetch_all(conn)
        .await?;
        let mut live = Vec::new();
        for row in &rows {
            if row.try_get::<String, _>("gate_state")? == "live" {
                live.push(row.try_get("gate_fingerprint")?);
            }
            if row.try_get::<String, _>("admin_state")? == "live" {
                live.push(row.try_get("admin_fingerprint")?);
            }
        }
        Ok(live)
    }

    /// Whether any of the given fingerprints is still live, which a
    /// rotation reads back where its revocation's answer was lost: one left
    /// live means the commit did not land, and a credential registered in
    /// between is another fingerprint and does not confuse the answer.
    pub async fn any_live_among(&self, fingerprints: &[String]) -> anyhow::Result<bool> {
        let live: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM agent \
             WHERE (gate_fingerprint = ANY($1) AND gate_state = 'live') \
                OR (admin_fingerprint = ANY($1) AND admin_state = 'live'))",
        )
        .bind(fingerprints)
        .fetch_one(&self.pool)
        .await?;
        Ok(live)
    }

    /// **The listener's start** (Spec 8, 2.12), in one transaction:
    /// increment the epoch, and set every plane recorded as connected to
    /// disconnected with the start's date, leaving an already-disconnected
    /// plane's date alone. Unconditional and not an observation. Answers
    /// the epoch this process lands under.
    pub async fn listener_start(&self) -> anyhow::Result<i64> {
        let mut tx = self.begin().await?;
        let epoch: i64 = sqlx::query_scalar(
            "UPDATE listener SET epoch = epoch + 1, started_at = now() RETURNING epoch",
        )
        .fetch_one(&mut *tx)
        .await?;
        for plane in ["gate", "admin"] {
            sqlx::query(audited(format!(
                "UPDATE agent SET {plane}_connected = false, {plane}_link_at = now(), \
                 {plane}_incarnation = NULL WHERE {plane}_connected"
            )))
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(epoch)
    }

    /// **Admission under the row's lock** (Spec 8): recheck that the
    /// credential is live, let the listener install the connection as the
    /// credential's live one (which refuses when one is already installed),
    /// and write the plane's link state connected with the incarnation and
    /// the observed address. The install runs while the lock is held, so a
    /// revocation either waits for this to commit and then closes what it
    /// finds installed, or committed first and the recheck refuses.
    // The row's identity, the connection's four facts, and the two hooks
    // that run under the row's lock: nine arguments, each one the lock
    // orders against the others.
    #[allow(clippy::too_many_arguments)]
    pub async fn admit(
        &self,
        agent_id: &AgentId,
        plane: Plane,
        fingerprint: &str,
        incarnation: i64,
        address: &str,
        ceiling: Option<&[String]>,
        door: Option<bool>,
        prove: impl AsyncFnOnce() -> Result<(), Refusal>,
        install: impl FnOnce() -> Result<(), Refusal>,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let p = plane_columns(plane);
        let mut tx = self.begin().await?;
        // **The recheck is of the credential this connection presented**,
        // its fingerprint as well as the plane's state: after a rotation the
        // plane is live again for the new fingerprint, and a connection on
        // the old one that passed the handshake's lookup before the
        // rotation committed must still be refused here.
        let row = sqlx::query(audited(format!(
            "SELECT {p}_state AS state, {p}_fingerprint AS fingerprint FROM agent \
             WHERE agent_id = $1 FOR UPDATE"
        )))
        .bind(agent_id.as_str())
        .fetch_one(&mut *tx)
        .await?;
        let state: String = row.try_get("state")?;
        // A plane not enrolled holds no fingerprint (migration 0033): a
        // connection that passed the handshake's lookup on a row a pairing
        // then set to `none` is refused `not_live` here, as a revoked one is.
        let bound: Option<String> = row.try_get("fingerprint")?;
        if state != "live" || bound.as_deref() != Some(fingerprint) {
            tx.rollback().await?;
            return Ok(Err(Refusal::NotLive));
        }
        // **Admission is coupled to ownership of the listener's lock**:
        // the caller proves it here, under the row's lock and before the
        // install, so nothing is admitted by a listener whose lock session
        // is gone. A refusal drops the transaction, which rolls back.
        if let Err(refusal) = prove().await {
            return Ok(Err(refusal));
        }
        if let Err(refusal) = install() {
            tx.rollback().await?;
            return Ok(Err(refusal));
        }
        sqlx::query(audited(format!(
            "UPDATE agent SET {p}_connected = true, {p}_link_at = now(), {p}_incarnation = $2, \
             {p}_address = $3, {p}_address_at = now(), setup_running = false WHERE agent_id = $1"
        )))
        .bind(agent_id.as_str())
        .bind(incarnation)
        .bind(address)
        .execute(&mut *tx)
        .await?;
        // **The ceiling's copy lands with the admission** (Spec 2.12, 8),
        // under the same lock, so the row's copy is the ceiling of the
        // connection the row records connected. Surfaces read it; the
        // listener authorizes against the live connection's own.
        if let Some(ceiling) = ceiling {
            sqlx::query(
                "UPDATE agent SET admin_ceiling = $2, admin_ceiling_at = now(), \
                 first_granted_at = CASE WHEN cardinality($2) > 0 \
                 THEN coalesce(first_granted_at, now()) ELSE first_granted_at END \
                 WHERE agent_id = $1",
            )
            .bind(agent_id.as_str())
            .bind(ceiling)
            .execute(&mut *tx)
            .await?;
        }
        // **The trace door's state lands with the admission too** (Spec
        // 2.12, 7.2): admin-con's word in its hello, dated at admission.
        if let Some(door) = door {
            sqlx::query(
                "UPDATE agent SET trace_door = $2, trace_door_at = now() WHERE agent_id = $1",
            )
            .bind(agent_id.as_str())
            .bind(door)
            .execute(&mut *tx)
            .await?;
        }
        #[cfg(test)]
        crate::deadline::hold::commit(crate::deadline::hold::Point::Admit).await;
        tx.commit().await?;
        #[cfg(test)]
        fail_after_commit("admit")?;
        Ok(Ok(()))
    }

    /// **A change of the trace door's state, bound to the incarnation**
    /// (Spec 2.12, 7.2): admin-con's word on its live connection, with its
    /// date, landing only while this incarnation is the row's live admin
    /// connection, as a link-state write does. Answers whether it landed.
    pub async fn land_door(
        &self,
        agent_id: &AgentId,
        incarnation: i64,
        open: bool,
        at: DateTime<Utc>,
    ) -> anyhow::Result<bool> {
        let landed = sqlx::query(audited(
            "UPDATE agent SET trace_door = $3, trace_door_at = $4 \
             WHERE agent_id = $1 AND admin_incarnation = $2"
                .to_owned(),
        ))
        .bind(agent_id.as_str())
        .bind(incarnation)
        .bind(open)
        .bind(at)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(landed == 1)
    }

    /// **Teardown under the row's lock, bound to the incarnation** (Spec
    /// 8): the disconnected write lands only while this incarnation is
    /// still the credential's live connection, and the listener's
    /// uninstall runs under the same lock, told whether the agent is **at
    /// rest** by the row: its load state read last is `unloaded`, and no
    /// transition stands. A state never read is not at rest (Spec 2.14).
    /// Answers whether the write landed; a stale teardown answers false and
    /// changes nothing.
    pub async fn teardown(
        &self,
        agent_id: &AgentId,
        plane: Plane,
        incarnation: i64,
        uninstall: impl FnOnce(bool),
    ) -> anyhow::Result<bool> {
        let tx = self.begin().await?;
        torn_down(tx, agent_id, plane, incarnation, uninstall).await
    }

    /// **A teardown tried again** (#163): as [`Self::teardown`], but a row
    /// that another holds is not waited for past [`RETRY_WAITS`], an error
    /// then, so that one such row holds no other's teardown back. The wait is
    /// the store's own to end: one that was only dropped here would go on at
    /// its connection, and each try would take one more of the pool.
    pub async fn teardown_again(
        &self,
        agent_id: &AgentId,
        plane: Plane,
        incarnation: i64,
    ) -> anyhow::Result<bool> {
        let mut tx = self.begin().await?;
        sqlx::query("SELECT set_config('lock_timeout', $1, true)")
            .bind(format!("{}ms", RETRY_WAITS.as_millis()))
            .execute(&mut *tx)
            .await?;
        torn_down(tx, agent_id, plane, incarnation, |_| {}).await
    }

    /// **The authority lock** (Spec 8): a session-level advisory lock on
    /// `AUTHORITY_LOCK_KEY`, taken on a connection of its own and released
    /// when the guard drops, held by every verb that mints a credential or
    /// replaces the authority across its store transaction and its file
    /// switch. Blocks until the lock is free, so such verbs run one at a
    /// time. Inside a bounded step every wait for a lock on this connection,
    /// this one and those of the write that follows on it, ends when the
    /// step does, so a step that is cut leaves no session waiting (#162).
    pub async fn authority_lock(&self) -> anyhow::Result<AuthorityLock> {
        let mut connection = self.pool.acquire().await?.detach();
        if let Some(limit) = crate::deadline::lock_limit() {
            sqlx::query("SELECT set_config('lock_timeout', $1, false)")
                .bind(limit)
                .execute(&mut connection)
                .await?;
        }
        sqlx::query("SELECT pg_advisory_lock($1)")
            .bind(crate::link::listener::AUTHORITY_LOCK_KEY)
            .execute(&mut connection)
            .await?;
        Ok(AuthorityLock { connection })
    }

    /// **The authority lock, waited for by `end`** (Spec 8.2): none where
    /// another write held it past the end. **One deadline spans the pool's
    /// checkout and the store's wait**: a checkout not made by the end
    /// answers none, an end passed once the connection is held answers none
    /// though the lock is free, and the store waits for what is left alone,
    /// `lock_timeout` on the lock's session, so a wait given up leaves no
    /// request for the lock past it.
    pub async fn authority_lock_by(
        &self,
        end: tokio::time::Instant,
    ) -> anyhow::Result<Option<AuthorityLock>> {
        let Ok(connection) = tokio::time::timeout_at(end, self.pool.acquire()).await else {
            return Ok(None);
        };
        let connection = connection?;
        let left = end.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return Ok(None);
        }
        let mut connection = connection.detach();
        // Zero turns the bound off, so the shortest is a millisecond.
        let millis = left.as_millis().clamp(1, i32::MAX as u128);
        sqlx::query("SELECT set_config('lock_timeout', $1, false)")
            .bind(format!("{millis}ms"))
            .execute(&mut connection)
            .await?;
        let taken = sqlx::query("SELECT pg_advisory_lock($1)")
            .bind(crate::link::listener::AUTHORITY_LOCK_KEY)
            .execute(&mut connection)
            .await;
        match taken {
            Ok(_) => {}
            Err(sqlx::Error::Database(e)) if e.code().as_deref() == Some("55P03") => {
                return Ok(None);
            }
            Err(e) => return Err(e.into()),
        }
        sqlx::query("RESET lock_timeout")
            .execute(&mut connection)
            .await?;
        Ok(Some(AuthorityLock { connection }))
    }

    /// **Run a closure under the row's lock and nothing else**: the cleanup
    /// the listener owes after a store error on a path that already
    /// installed, so the live map is mutated under the same exclusion as
    /// every other path.
    pub async fn with_row_lock(&self, agent_id: &AgentId, f: impl FnOnce()) -> anyhow::Result<()> {
        let mut tx = self.begin().await?;
        lock_row(&mut tx, agent_id).await?;
        f();
        tx.commit().await?;
        Ok(())
    }

    /// **Land an observation** (Spec 2.12): the tuple and the load state as
    /// admin reported them, each taking this observation only where its
    /// arrival sequence (epoch, arrival) is higher than the stored one. **A
    /// transition moves the load's sequence and keeps its state**, so it
    /// stands only over states older than itself, and the next state, newer
    /// by the same sequence, ends it. The
    /// source date is kept for display and decides nothing. Answers whether
    /// the row took it.
    pub async fn land_observation(
        &self,
        agent_id: &AgentId,
        observation: &Observation,
        epoch: i64,
        arrival: i64,
    ) -> anyhow::Result<bool> {
        // **Which loop ran is written wherever the tuple is** (Spec 2.12,
        // the Planner's ruling of 2026-11-26): a tuple written with a load,
        // the live load event's payload or a `show` answer's `load`, carries
        // a `composer`, read by one allow-list; a tuple cleared (an unload,
        // a `show` at rest) or kept leaves the member, which names the loop
        // of the last load. In this one statement, under its arrival
        // sequence, so a replayed or older observation never moves it.
        // **The date is a live load event's always, and a `show`'s only
        // where it changes the member** (the Planner's decision of
        // 2026-11-26): a `show`'s date is its arrival, and a connection
        // opening a day after the load names no load of that day.
        let loop_ran = match &observation.tuple {
            TupleWrite::Write(Some(tuple)) => {
                Some(crate::store::loop_text::loop_ran_of(tuple.get("composer")))
            }
            TupleWrite::Write(None) | TupleWrite::Keep => None,
        };
        let affected = sqlx::query(
            "UPDATE agent SET \
               load_state = CASE WHEN $11 = 'record' THEN load_state ELSE $2 END, \
               load_state_at = CASE WHEN $11 = 'record' THEN load_state_at ELSE $3 END, \
               load_epoch = $4, load_arrival = $5, \
               in_transition_at = CASE $11 WHEN 'record' THEN $3 WHEN 'end' THEN NULL \
                 ELSE in_transition_at END, \
               tuple = CASE WHEN $8 THEN tuple ELSE $6 END, \
               tuple_at = CASE WHEN $8 THEN tuple_at ELSE $3 END, \
               tuple_epoch = CASE WHEN $8 THEN tuple_epoch ELSE $4 END, \
               tuple_arrival = CASE WHEN $8 THEN tuple_arrival ELSE $5 END, \
               tuple_source = CASE WHEN $8 THEN tuple_source ELSE $7 END, \
               constituents = CASE WHEN $9 THEN constituents ELSE $10 END, \
               constituents_at = CASE WHEN $9 THEN constituents_at ELSE $3 END, \
               state_source = CASE WHEN $11 = 'record' THEN state_source ELSE $7 END, \
               loop_ran = CASE WHEN $12 THEN $13 ELSE loop_ran END, \
               loop_ran_at = CASE WHEN $12 AND ($7 = 'event' OR loop_ran_at IS NULL \
                 OR loop_ran IS DISTINCT FROM $13) THEN $3 ELSE loop_ran_at END \
             WHERE agent_id = $1 \
               AND (load_epoch IS NULL OR (load_epoch, load_arrival) < ($4, $5)) \
               AND (tuple_epoch IS NULL OR (tuple_epoch, tuple_arrival) < ($4, $5))",
        )
        .bind(agent_id.as_str())
        .bind(&observation.load_state)
        .bind(observation.at)
        .bind(epoch)
        .bind(arrival)
        .bind(match &observation.tuple {
            TupleWrite::Write(tuple) => tuple.clone(),
            TupleWrite::Keep => None,
        })
        .bind(observation.source)
        .bind(matches!(observation.tuple, TupleWrite::Keep))
        .bind(matches!(observation.constituents, ConstituentsWrite::Keep))
        .bind(match &observation.constituents {
            ConstituentsWrite::Write(pids) => pids.clone(),
            ConstituentsWrite::Keep => None,
        })
        .bind(observation.transition.as_str())
        .bind(loop_ran.is_some())
        .bind(loop_ran.flatten())
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(affected == 1)
    }
}

impl Store {
    /// **The gate enrolled at the loop's install** (Spec 2.12, 7.4): in one
    /// transaction on the authority lock's connection, the identity
    /// exclusion held shared, the person's session and their `install-loop`
    /// grant on the agent checked again, the row locked and read again, and
    /// the gate moved from `none` to `live` with the fingerprint of the
    /// certificate signed and the authority's, the row's author the person
    /// and its version moved; the act's `ok` outcome commits with it. A gate
    /// read as anything but `none`, an admin plane no longer live, an
    /// admin credential not the one live when gate-con's request was asked
    /// (`asked_over`, its fingerprint: a pairing since replaced the box), or
    /// an authority gone writes nothing and answers why.
    pub async fn enroll_gate_on(
        conn: &mut sqlx::PgConnection,
        by: Enrolling<'_>,
        agent: &AgentId,
        fingerprint: &str,
        authority: &str,
        asked_over: &str,
    ) -> anyhow::Result<Result<(), GateNotEnrolled>> {
        let mut tx = conn.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock_shared($1)")
            .bind(crate::store::identity::IDENTITY_LOCK_KEY)
            .execute(&mut *tx)
            .await?;
        let stands = crate::store::identity::session_stands(&mut tx, by.session_id, by.person)
            .await?
            && crate::store::access::verbs_granted_in(&mut tx, by.person, agent)
                .await?
                .is_some_and(|verbs| verbs.contains("install-loop"));
        if !stands {
            return Ok(Err(GateNotEnrolled::AuthorityGone));
        }
        lock_row(&mut tx, agent).await?;
        let row = sqlx::query(
            "SELECT gate_state, admin_state, admin_fingerprint FROM agent WHERE agent_id = $1",
        )
        .bind(agent.as_str())
        .fetch_one(&mut *tx)
        .await?;
        if row.try_get::<String, _>("gate_state")? != "none" {
            return Ok(Err(GateNotEnrolled::NotNone));
        }
        if row.try_get::<String, _>("admin_state")? != "live" {
            return Ok(Err(GateNotEnrolled::AdminNotLive));
        }
        // **The box the request came from is still the one paired**: a
        // replacement pairing between the request and this lock moves the
        // admin credential and sets the gate to `none`, and the request's
        // key is the replaced box's.
        if row
            .try_get::<Option<String>, _>("admin_fingerprint")?
            .as_deref()
            != Some(asked_over)
        {
            return Ok(Err(GateNotEnrolled::AdminReplaced));
        }
        let affected = sqlx::query(
            "UPDATE agent SET \
               gate_fingerprint = $2, gate_state = 'live', gate_state_at = clock_timestamp(), \
               gate_authority = $3, author = $4, version = version + 1 \
             WHERE agent_id = $1 AND gate_state = 'none'",
        )
        .bind(agent.as_str())
        .bind(fingerprint)
        .bind(authority)
        .bind(by.person)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if affected != 1 {
            anyhow::bail!("the row's gate moved under its lock");
        }
        crate::store::commit::commit_with_outcome(tx, "enroll_gate", by.store, by.first).await?;
        Ok(Ok(()))
    }
}

async fn lock_row(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    agent_id: &AgentId,
) -> anyhow::Result<()> {
    sqlx::query("SELECT 1 FROM agent WHERE agent_id = $1 FOR UPDATE")
        .bind(agent_id.as_str())
        .fetch_one(&mut **tx)
        .await?;
    Ok(())
}

async fn notify(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    fingerprint: &str,
) -> anyhow::Result<()> {
    sqlx::query("SELECT pg_notify($1, $2)")
        .bind(REVOCATION_CHANNEL)
        .bind(fingerprint)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// **A new register row's members**, the one insert registration and an
/// appliance's pairing share (Spec 8.2): the pairing's check is a register
/// write of its own and never registration's, which retires a live row of
/// the same box and name before this insert.
struct NewRow<'a> {
    agent_id: &'a AgentId,
    name: &'a str,
    r#box: &'a str,
    author: Option<&'a str>,
    /// Absent for an appliance's pairing, whose gate plane is not
    /// enrolled (Spec 2.12): its state and authority are written `none`
    /// and absent with it.
    gate_fingerprint: Option<&'a str>,
    admin_fingerprint: &'a str,
    authority: &'a str,
    setup_running: bool,
}

async fn insert_row(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    row: &NewRow<'_>,
) -> anyhow::Result<String> {
    Ok(sqlx::query_scalar(
        "INSERT INTO agent (agent_id, name, box, author, gate_fingerprint, admin_fingerprint, \
         gate_authority, admin_authority, setup_running, gate_state, gate_state_at, admin_state_at) \
         VALUES ($7, $1, $2, $3, $4, $5, CASE WHEN $4::text IS NULL THEN NULL ELSE $6 END, $6, $8, \
           CASE WHEN $4::text IS NULL THEN 'none' ELSE 'live' END, clock_timestamp(), clock_timestamp()) \
         RETURNING agent_id",
    )
    .bind(row.name)
    .bind(row.r#box)
    .bind(row.author)
    .bind(row.gate_fingerprint)
    .bind(row.admin_fingerprint)
    .bind(row.authority)
    .bind(row.agent_id.as_str())
    .bind(row.setup_running)
    .fetch_one(&mut **tx)
    .await?)
}

/// **What an appliance's pairing writes** (Spec 8.2): `pair`, a new row
/// under an identity minted for it, or `replace box`, the live row whose
/// box it sets to the new box's claim.
#[derive(Debug, Clone)]
pub enum PairingAct {
    Pair(AgentId),
    Replace(AgentId),
}

impl PairingAct {
    pub fn agent_id(&self) -> &AgentId {
        match self {
            PairingAct::Pair(id) | PairingAct::Replace(id) => id,
        }
    }

    /// The audit's action, and the setup's record of which write it was.
    pub fn action(&self) -> &'static str {
        match self {
            PairingAct::Pair(_) => "pair",
            PairingAct::Replace(_) => "replace box",
        }
    }
}

/// **Why the pairing's register write refuses** (Spec 8.2, steps 1 and 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingRefusal {
    /// The setup left its pairing step: confirmed, or paired already.
    SetupClosed,
    /// A live row other than the one replaced holds the box the connection
    /// claims and the setup's name.
    BoxAndNameLive,
    /// The row a replacement names holds no live credential.
    Retired,
    /// Five misses closed the setup's code field since the match: the
    /// entry's lock is the guard, and this its second (Spec 8.2).
    FieldClosed,
    /// The Pair step's pairing names an agent an open setup holds, so the
    /// setup it would make cannot stand (Spec 8.2).
    NameHeld,
}

impl PairingRefusal {
    /// The reason the box reads (Spec 8.2, `pair`'s `refused` line). A
    /// retired replacement and a closed field are the setup's own refusal
    /// to the box, since the setup can go no further as entered.
    pub fn reason(&self) -> &'static str {
        use crate::link::frames::pair_reason;
        match self {
            PairingRefusal::SetupClosed
            | PairingRefusal::Retired
            | PairingRefusal::FieldClosed
            | PairingRefusal::NameHeld => pair_reason::SETUP_CLOSED,
            PairingRefusal::BoxAndNameLive => pair_reason::BOX_AND_NAME_LIVE,
        }
    }
}

impl std::fmt::Display for PairingRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            PairingRefusal::SetupClosed => "the setup has left its pairing step",
            PairingRefusal::BoxAndNameLive => {
                "an agent of this name on this machine exists already"
            }
            PairingRefusal::Retired => "the row the replacement names was retired",
            PairingRefusal::FieldClosed => {
                "five misses closed the setup's code field for ten minutes from the fifth"
            }
            PairingRefusal::NameHeld => "an open setup holds the agent's name",
        })
    }
}

/// **The pairing as the exchange's register write reads it**: the setup,
/// the act, the box the connection claims and the setup's name.
pub struct Pairing<'a> {
    pub setup_id: &'a str,
    pub act: &'a PairingAct,
    pub r#box: &'a str,
    pub name: &'a str,
    /// **The Pair step's pairing makes its setup** (Spec 8.2, the brief of
    /// 2026-11-25): the person who named the agent, the setup `setup_id`
    /// written with the row in step 6's transaction, a virtual machine, and
    /// nothing written before the code matched. None pairs a setup that
    /// stands, begun before the Pair step named agents in one form.
    pub begun_by: Option<&'a str>,
}

/// The replaced row as its lock read it: its version, its box and the two
/// fingerprints the replacement revokes.
struct Replaced {
    version: i64,
    r#box: String,
    /// The row's fingerprints that stand, a gate not enrolled holding none.
    fingerprints: Vec<String>,
}

/// **The pairing still stands**, read under the setup's lock and the rows'
/// (Spec 8.2): the setup in its pairing step, a replaced row live, and no
/// other live row holding the claimed box and the setup's name.
async fn pairing_stands(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pairing: &Pairing<'_>,
) -> anyhow::Result<Result<Option<Replaced>, PairingRefusal>> {
    if pairing.begun_by.is_some() {
        return made_stands(tx, pairing).await;
    }
    let setup = sqlx::query(
        "SELECT name, state, agent_id, COALESCE(code_closed_until > now(), false) AS closed \
         FROM agent_setup WHERE setup_id = $1 FOR UPDATE",
    )
    .bind(pairing.setup_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(setup) = setup.filter(|row| {
        row.get::<String, _>("state") == "open"
            && row.get::<Option<String>, _>("agent_id").is_none()
            && row.get::<String, _>("name") == pairing.name
    }) else {
        return Ok(Err(PairingRefusal::SetupClosed));
    };
    // **A field five misses closed refuses the pairing** (Spec 8.2), a
    // second guard beside the entry's lock.
    if setup.get::<bool, _>("closed") {
        return Ok(Err(PairingRefusal::FieldClosed));
    }
    let replaced = match pairing.act {
        PairingAct::Pair(_) => None,
        PairingAct::Replace(id) => {
            let row = sqlx::query(
                "SELECT version, box, name, gate_fingerprint, admin_fingerprint FROM agent \
                 WHERE agent_id = $1 AND (gate_state = 'live' OR admin_state = 'live') \
                 FOR UPDATE",
            )
            .bind(id.as_str())
            .fetch_optional(&mut **tx)
            .await?;
            match row {
                Some(row) if row.get::<String, _>("name") == pairing.name => Some(Replaced {
                    version: row.get("version"),
                    r#box: row.get("box"),
                    fingerprints: [
                        row.get::<Option<String>, _>("gate_fingerprint"),
                        row.get::<Option<String>, _>("admin_fingerprint"),
                    ]
                    .into_iter()
                    .flatten()
                    .collect(),
                }),
                _ => return Ok(Err(PairingRefusal::Retired)),
            }
        }
    };
    let live = sqlx::query(
        "SELECT agent_id FROM agent WHERE box = $1 AND name = $2 \
         AND (gate_state = 'live' OR admin_state = 'live') AND agent_id <> $3 FOR UPDATE",
    )
    .bind(pairing.r#box)
    .bind(pairing.name)
    .bind(pairing.act.agent_id().as_str())
    .fetch_optional(&mut **tx)
    .await?;
    if live.is_some() {
        return Ok(Err(PairingRefusal::BoxAndNameLive));
    }
    Ok(Ok(replaced))
}

/// **The Pair step's pairing still stands** (Spec 8.2): no setup of its
/// identity, no open setup holding the name, a new row's act, and no live
/// row holding the claimed box and the name. The setup's own insert, under
/// the one-open index, decides a race the read cannot lock.
async fn made_stands(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pairing: &Pairing<'_>,
) -> anyhow::Result<Result<Option<Replaced>, PairingRefusal>> {
    let PairingAct::Pair(_) = pairing.act else {
        return Ok(Err(PairingRefusal::SetupClosed));
    };
    let held: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM agent_setup WHERE setup_id = $1) \
         OR EXISTS (SELECT 1 FROM agent_setup WHERE name = $2 AND state = 'open')",
    )
    .bind(pairing.setup_id)
    .bind(pairing.name)
    .fetch_one(&mut **tx)
    .await?;
    if held {
        return Ok(Err(PairingRefusal::NameHeld));
    }
    let live = sqlx::query(
        "SELECT agent_id FROM agent WHERE box = $1 AND name = $2 \
         AND (gate_state = 'live' OR admin_state = 'live') FOR UPDATE",
    )
    .bind(pairing.r#box)
    .bind(pairing.name)
    .fetch_optional(&mut **tx)
    .await?;
    if live.is_some() {
        return Ok(Err(PairingRefusal::BoxAndNameLive));
    }
    Ok(Ok(None))
}

impl Store {
    /// **The exchange's step 1** (Spec 8.2), on the authority lock's own
    /// connection: `setup_closed` where the setup left its pairing step,
    /// and `box_and_name_live` where a live row holds the claimed box and
    /// the setup's name, read under the rows' locks and writing nothing,
    /// so registration's retire of such a row stays registration's alone.
    pub async fn pairing_check_on(
        conn: &mut sqlx::PgConnection,
        pairing: &Pairing<'_>,
    ) -> anyhow::Result<Result<(), PairingRefusal>> {
        let mut tx = conn.begin().await?;
        let stands = pairing_stands(&mut tx, pairing).await?;
        tx.rollback().await?;
        Ok(stands.map(|_| ()))
    }

    /// **The exchange's step 6** (Spec 8.2), on the authority lock's own
    /// connection, after the box's word: one identity transaction that
    /// re-checks the session and the admin grant, reads the pairing again
    /// under its locks, writes the row with admin-con's fingerprint live
    /// and the gate plane not enrolled, or for a replacement keeps the box
    /// the row held and sets the new one, links
    /// the setup, and commits with the audit's outcome. Answers the
    /// fingerprints a replacement revoked, whose connections close.
    pub async fn pairing_write_on(
        conn: &mut sqlx::PgConnection,
        admin: AdminWrite<'_>,
        pairing: &Pairing<'_>,
        admin_fingerprint: &str,
        authority: &str,
        reports: &[crate::link::frames::PairReport],
    ) -> anyhow::Result<Result<Vec<String>, PairingRefusal>> {
        let mut tx = conn.begin().await?;
        admin.stands(&mut tx).await?;
        let replaced = match pairing_stands(&mut tx, pairing).await? {
            Ok(replaced) => replaced,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let id = pairing.act.agent_id();
        let mut revoked = Vec::new();
        match replaced {
            None => {
                insert_row(
                    &mut tx,
                    &NewRow {
                        agent_id: id,
                        name: pairing.name,
                        r#box: pairing.r#box,
                        author: Some(admin.person),
                        gate_fingerprint: None,
                        admin_fingerprint,
                        authority,
                        setup_running: true,
                    },
                )
                .await?;
            }
            Some(replaced) => {
                // **The box the row held is kept** (Spec 2.12) before the
                // row's box moves, which the schema allows only beside it.
                sqlx::query("INSERT INTO agent_box (agent_id, box, setup_id) VALUES ($1, $2, $3)")
                    .bind(id.as_str())
                    .bind(&replaced.r#box)
                    .bind(pairing.setup_id)
                    .execute(&mut *tx)
                    .await?;
                let affected = sqlx::query(
                    "UPDATE agent SET box = $3, \
                       gate_fingerprint = NULL, gate_state = 'none', gate_state_at = clock_timestamp(), \
                       admin_fingerprint = $4, admin_state = 'live', admin_state_at = clock_timestamp(), \
                       gate_authority = NULL, admin_authority = $5, \
                       gate_link_at = CASE WHEN gate_connected THEN now() ELSE gate_link_at END, \
                       admin_link_at = CASE WHEN admin_connected THEN now() ELSE admin_link_at END, \
                       gate_connected = false, admin_connected = false, \
                       gate_incarnation = NULL, admin_incarnation = NULL, \
                       setup_running = true, author = $6, version = version + 1 \
                     WHERE agent_id = $1 AND version = $2",
                )
                .bind(id.as_str())
                .bind(replaced.version)
                .bind(pairing.r#box)
                .bind(admin_fingerprint)
                .bind(authority)
                .bind(admin.person)
                .execute(&mut *tx)
                .await?
                .rows_affected();
                if affected != 1 {
                    anyhow::bail!("the replaced row moved under its lock");
                }
                for fp in replaced.fingerprints {
                    notify(&mut tx, &fp).await?;
                    revoked.push(fp);
                }
            }
        }
        match pairing.begun_by {
            // **The Pair step's setup is made here, paired**, with the row, a
            // virtual machine (the checkbox's ruled start and the
            // requirements' "This version covers VMs only"); an open setup
            // of the name that landed since the read refuses it, writing
            // nothing.
            Some(begun_by) => {
                let made = sqlx::query(
                    "INSERT INTO agent_setup \
                       (setup_id, name, begun_by, virtual_machine, agent_id, paired_as, paired_at) \
                     VALUES ($1, $2, $3, TRUE, $4, $5, now()) \
                     ON CONFLICT (name) WHERE state = 'open' DO NOTHING",
                )
                .bind(pairing.setup_id)
                .bind(pairing.name)
                .bind(begun_by)
                .bind(id.as_str())
                .bind(pairing.act.action())
                .execute(&mut *tx)
                .await?
                .rows_affected();
                if made != 1 {
                    return Ok(Err(PairingRefusal::NameHeld));
                }
            }
            None => {
                let linked = sqlx::query(
                    "UPDATE agent_setup SET agent_id = $1, paired_as = $2, paired_at = now(), \
                     version = version + 1 WHERE setup_id = $3 AND state = 'open' AND agent_id IS NULL",
                )
                .bind(id.as_str())
                .bind(pairing.act.action())
                .bind(pairing.setup_id)
                .execute(&mut *tx)
                .await?
                .rows_affected();
                if linked != 1 {
                    anyhow::bail!("the setup moved under its lock");
                }
            }
        }
        // **The reports land with the row** (Spec 8.2), each the latest of
        // its stage, in this one transaction: a page that says paired holds
        // the receipt, and a write that does not commit leaves neither.
        for report in reports {
            sqlx::query(
                "INSERT INTO agent_setup_report (setup_id, stage, report, arrived_at) \
                 VALUES ($1, $2, $3, now()) \
                 ON CONFLICT (setup_id, stage) \
                 DO UPDATE SET report = EXCLUDED.report, arrived_at = EXCLUDED.arrived_at",
            )
            .bind(pairing.setup_id)
            .bind(report.stage.as_str())
            .bind(&report.report)
            .execute(&mut *tx)
            .await?;
        }
        admin.commit(tx, pairing.act.action()).await?;
        for report in reports {
            if let Err(refused) = crate::survey::read(report.report.as_bytes()) {
                tracing::warn!(
                    setup = %pairing.setup_id,
                    stage = report.stage.as_str(),
                    cause = refused.cause.number(),
                    detail = %refused.detail,
                    "the survey's reader refused a setup report"
                );
            }
        }
        Ok(Ok(revoked))
    }

    /// **The live rows holding a name**, for the Pair page (Spec 8.2):
    /// each row's box and its live credentials, as the register keeps them,
    /// which is what a pairing's write made whether its answer was lost or
    /// not.
    pub async fn live_rows_named(&self, name: &str) -> anyhow::Result<Vec<Agent>> {
        let rows = sqlx::query(audited(format!(
            "SELECT {COLUMNS} FROM agent WHERE name = $1 \
             AND (gate_state = 'live' OR admin_state = 'live') ORDER BY box, registered_at"
        )))
        .bind(name)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(agent_from_row).collect()
    }

    /// **The boxes a row held**, oldest first (Spec 2.12): each with the
    /// time a replacement moved it.
    pub async fn boxes_held(
        &self,
        agent_id: &AgentId,
    ) -> anyhow::Result<Vec<(String, DateTime<Utc>)>> {
        let rows = sqlx::query(
            "SELECT box, replaced_at FROM agent_box WHERE agent_id = $1 ORDER BY replaced_at",
        )
        .bind(agent_id.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| (r.get("box"), r.get("replaced_at")))
            .collect())
    }
}

#[cfg(test)]
mod acts_tests;
