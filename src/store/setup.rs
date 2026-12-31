//! conforms: web-the-start-page-refuses-every-name-the-box-refuses
//! conforms: web-an-open-setups-adapter-pick-can-be-dropped-and-a-confirmed-setups-cannot
//! conforms: web-a-new-setups-checkbox-starts-checked
//!
//! **The agent's setup** (Spec 6.2, migration `0026`): one row per setup,
//! mutable until Confirm, written by an admin alone. Each write takes the
//! identity exclusion, re-checks the admin's session and grant inside its
//! transaction (`admin::authorized`), checks the version the page read, and
//! commits with its `ok` outcome, as every admin write does (Spec 2.13).
//! The setup pages write no declaration row. Confirm and the tuple it
//! writes are `tuple.rs`'s.

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::hugging_face::{RepoFile, RepoId};
use crate::store::Store;
use crate::store::admin::{Refusal, authorized};
use crate::store::commit::commit_with_outcome;
use crate::store::model_pull::insert_pull;

/// The most characters an agent's name runs to, `create-agent.sh`'s bound
/// at WeaverAgent's `6b91747e`.
pub const NAME_MOST: usize = 16;

/// **The box's max-tokens-per-turn** (Spec 6.2, `toddwbucy/WeaverAgent#580`):
/// the agent-creation tool writes 4096 into every declaration it lays and
/// refuses a context capacity below it, since a capacity under the per-turn
/// ceiling makes an agent whose turn can exceed its whole context, which an
/// appliance fixes only by taking the agent down and creating it again. So
/// the placement page's context length is bounded below by it, and the
/// deployment tuple carries it beside the context length. This constant is
/// the one place it is written, so a later per-agent value replaces it here.
pub const MAX_TOKENS_PER_TURN: i64 = 4096;

/// **Why the appliance refuses an adapter's scale**, where it does (Spec
/// 6.2; the walk of `toddwbucy/WeaverAgent#907`): one below zero, or one
/// past the largest finite number of 32 bits, which its loader reads the
/// scale into. A negative zero is taken, as the appliance takes it. The
/// bound is the setup's alone: a declaration made another way is judged by
/// its own reader.
pub fn scale_refused(scale: f64) -> Option<String> {
    let most = f64::from(f32::MAX);
    (scale < 0.0 || scale > most).then(|| {
        format!("an adapter's scale is from 0 to {most:e}, the range the appliance takes, and {scale:?} is outside it")
    })
}

/// **The names no agent takes, each with why**, which the character rule
/// below admits, so they are refused by name: the two `weaver-admin-Spec`
/// section 4 reserves whole, at WeaverAgent's `6b91747e`, every reserved
/// suffix of that section holding a `-`, which the character rule refuses;
/// and `stack`, a folder the appliance keeps beside each agent's own folder,
/// named after the agent, refused on the operator's ruling of 2026-11-26
/// ("75 (e). Yes, refuse stack."). **Every name beginning `admin` is
/// refused too** ([`ADMIN`]): the operator's ruling of 2026-11-26 refuses an
/// agent named `admin` ("Refuse on the appliance any agent named admin,
/// admincon or gatecon"), and the appliance's agent-creation script refuses
/// every name beginning so, since the appliance keeps its administrative
/// configuration in folders so named beside each agent's own (WeaverAgent's
/// `deploy/create-agent.sh` at `623fef40`). Migration `0044` holds the same
/// in the store's CHECK.
const RESERVED: [(&str, &str); 3] = [
    ("gatecon", ACCOUNT),
    ("admincon", ACCOUNT),
    ("stack", FOLDER),
];

/// **The beginning no agent's name takes**, and why: the appliance keeps
/// its administrative configuration in folders whose names begin so.
const ADMIN: &str = "admin";

/// Why a name beginning [`ADMIN`] is refused.
const ADMIN_FOLDERS: &str = "a name beginning with admin is refused: the appliance keeps its administrative configuration in folders so named, beside each agent's own, so no agent's name begins with it";

/// Why a name of one of the appliance's own accounts is refused.
const ACCOUNT: &str = "that name names one of a box's own accounts, so no agent takes it";

/// Why a name of one of the appliance's own folders is refused.
const FOLDER: &str =
    "that name names a folder the appliance keeps beside each agent's own, so no agent takes it";

/// **The names the rule refuses past its letters and its length, said
/// beside the name's field** (Spec 6.2): every one of [`RESERVED`] and the
/// beginning [`ADMIN`], made from both, so the page cannot leave one out. A
/// reserved name that begins so is said by the beginning.
pub fn reserved_said() -> String {
    format!(
        "No agent is named {}, and no agent's name begins with {ADMIN}: the appliance keeps those for its own accounts and folders.",
        reserved_past_admin().join(" or ")
    )
}

/// The reserved names the beginning [`ADMIN`] does not say already.
fn reserved_past_admin() -> Vec<&'static str> {
    RESERVED
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| !name.starts_with(ADMIN))
        .collect()
}

/// **The same rule, said on the Register page** (Spec 2.13), which takes
/// the register's wider grammar and refuses none of these: a name out of
/// the rule is one the appliance's agent-creation script refuses later.
pub fn appliance_rule_said() -> String {
    format!(
        "This form takes more names than an appliance does. For an agent the appliance's own script will make, the name is a lowercase letter, then lowercase letters and digits, 2 to {NAME_MOST} characters in all, never {}, and never one that begins with {ADMIN}.",
        reserved_past_admin().join(" or ")
    )
}

/// **The start page's rule** (Spec 6.2): the name as given, or why it is
/// refused. A lowercase letter, then lowercase letters and digits, 2 to 16
/// characters in all, which is `create-agent.sh`'s rule, read again at
/// WeaverAgent's `3d54fb6d` on 2026-12-27 and the same, and refuses every
/// character admin's name rule refuses, and neither name admin's rule
/// reserves whole. A name either rule refuses could not stand on a box. The
/// store's CHECK holds the same rule, so a page that took a refused name
/// would meet a fault, never a row.
pub fn agent_name(name: &str) -> Result<&str, &'static str> {
    let mut chars = name.chars();
    match chars.next() {
        None => return Err("a name is required"),
        Some(c) if !c.is_ascii_lowercase() => {
            return Err("a name begins with a lowercase letter, a to z");
        }
        Some(_) => {}
    }
    if !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) {
        return Err("a name holds lowercase letters and digits alone");
    }
    if name.len() < 2 {
        return Err("a name is 2 characters at least");
    }
    if name.len() > NAME_MOST {
        return Err("a name is 16 characters at most");
    }
    if let Some((_, why)) = RESERVED.iter().find(|(reserved, _)| *reserved == name) {
        return Err(why);
    }
    if name.starts_with(ADMIN) {
        return Err(ADMIN_FOLDERS);
    }
    Ok(name)
}

/// A setup, as the pages read it.
#[derive(Debug, Clone)]
pub struct Setup {
    pub setup_id: String,
    pub name: String,
    pub virtual_machine: bool,
    /// The name of the person who began it.
    pub begun_by: String,
    pub begun_at: DateTime<Utc>,
    /// `open` or `confirmed`.
    pub state: String,
    /// The context length the placement page kept, and none until it does.
    pub context_length: Option<i64>,
    /// The turn context the placement page kept, and none until it does.
    pub turn_context: Option<String>,
    /// The devices the placement page kept, ascending, and none until it
    /// does.
    pub devices: Option<Vec<i32>>,
    pub version: i64,
    /// **The pairing's link** (Spec 6.2, 8.2): the register row the
    /// exchange wrote or whose box it set, and which write it was, `pair`
    /// or `replace box`. None while the setup is in its pairing step.
    pub paired: Option<(String, String)>,
    /// The code field's misses since it last opened, under five.
    pub code_misses: i16,
    /// Until when the code field is closed, five misses having closed it.
    pub code_closed_until: Option<DateTime<Utc>>,
}

impl Setup {
    /// **In its pairing step** (Spec 8.2): open, and no pairing linked.
    pub fn in_pairing_step(&self) -> bool {
        self.state == "open" && self.paired.is_none()
    }

    /// The code field is closed at `now`, five misses having closed it.
    pub fn code_closed(&self, now: DateTime<Utc>) -> bool {
        self.code_closed_until.is_some_and(|until| until > now)
    }
}

fn setup_of(r: &sqlx::postgres::PgRow) -> Setup {
    Setup {
        setup_id: r.get("setup_id"),
        name: r.get("name"),
        virtual_machine: r.get("virtual_machine"),
        begun_by: r.get("begun_by"),
        begun_at: r.get("begun_at"),
        state: r.get("state"),
        context_length: r.get("context_length"),
        turn_context: r.get("turn_context"),
        devices: r.get("devices"),
        version: r.get("version"),
        paired: r
            .get::<Option<String>, _>("agent_id")
            .zip(r.get::<Option<String>, _>("paired_as")),
        code_misses: r.get("code_misses"),
        code_closed_until: r.get("code_closed_until"),
    }
}

const SELECT: &str = "SELECT s.setup_id, s.name, s.virtual_machine, p.name AS begun_by, \
     s.begun_at, s.state, s.context_length, s.turn_context, s.devices, s.version, \
     s.agent_id, s.paired_as, s.code_misses, s.code_closed_until \
     FROM agent_setup s JOIN person p ON p.person_id = s.begun_by";

impl Store {
    /// **The setups left open**, the oldest first, for the start page and
    /// The Pair step.
    pub async fn open_setups(&self) -> anyhow::Result<Vec<Setup>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE s.state = 'open' ORDER BY s.begun_at, s.setup_id"
        )))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(setup_of).collect())
    }

    /// **The setups paired and not yet built** (Spec 6.6), the oldest first:
    /// an open one, or a confirmed one whose tuple's latest check did not
    /// pass, or none was made, with no schema laid. An agent set up before
    /// the check was one is past Build once its schema is laid, and a
    /// retired one is built no more.
    pub async fn unbuilt_setups(&self) -> anyhow::Result<Vec<Setup>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} JOIN agent a ON a.agent_id = s.agent_id \
             WHERE (a.gate_state = 'live' OR a.admin_state = 'live') \
             AND (s.state = 'open' OR ( \
               'model_checked' IS DISTINCT FROM ( \
                 SELECT c.kind FROM deployment_tuple t JOIN model_check c USING (tuple_id) \
                 WHERE t.setup_id = s.setup_id \
                 ORDER BY c.answered_at DESC, c.first_record DESC LIMIT 1) \
               AND NOT EXISTS (SELECT 1 FROM schema_lay l \
                 JOIN schema_lay_answer w USING (first_record) \
                 WHERE l.agent_id = s.agent_id))) \
             ORDER BY s.begun_at, s.setup_id"
        )))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(setup_of).collect())
    }

    /// **The setups the Agents list names** (Spec 2.8): every open setup,
    /// and every confirmed one its pairing linked to a register row, the
    /// oldest first, each with whether any of its declaration is kept (a
    /// model picked, or the placement kept), which tells declaring from
    /// paired.
    pub async fn listed_setups(&self) -> anyhow::Result<Vec<(Setup, bool)>> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT s.*, (s.context_length IS NOT NULL OR s.turn_context IS NOT NULL \
             OR s.devices IS NOT NULL OR EXISTS \
             (SELECT 1 FROM agent_setup_model m WHERE m.setup_id = s.setup_id)) AS declared \
             FROM ({SELECT}) s \
             WHERE s.state = 'open' OR s.agent_id IS NOT NULL \
             ORDER BY s.begun_at, s.setup_id"
        )))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| (setup_of(r), r.get("declared")))
            .collect())
    }

    /// **Whether an open setup holds `name`, and if so whether its box is
    /// paired**, for the Pair step's entry (Spec 8.2): one setup holds a name at
    /// a time, and the exchange's insert decides a race past this read.
    /// `None` where no open setup holds it, else `Some(paired)`, a setup
    /// begun the old way and never paired answering `Some(false)`.
    pub async fn open_setup_named(&self, name: &str) -> anyhow::Result<Option<bool>> {
        Ok(sqlx::query_scalar(
            "SELECT agent_id IS NOT NULL AND paired_as IS NOT NULL \
             FROM agent_setup WHERE name = $1 AND state = 'open'",
        )
        .bind(name)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// **The setup paired to `agent`**, the latest begun, or `None`: the
    /// Loop page's rail, which shows the setup as it stands now (Spec 6.3).
    pub async fn setup_of_agent(&self, agent: &str) -> anyhow::Result<Option<Setup>> {
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE s.agent_id = $1 ORDER BY s.begun_at DESC, s.setup_id DESC LIMIT 1"
        )))
        .bind(agent)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.as_ref().map(setup_of))
    }

    /// **The confirmed setup paired to `agent`**, the latest begun, or
    /// `None`: the Loop page's deployment record (Spec 6.3). A `replace
    /// box` pairs an open setup to an agent whose confirmed one still
    /// stands, so the record is read from the confirmed one, never from
    /// whichever setup was begun last.
    pub async fn confirmed_setup_of_agent(&self, agent: &str) -> anyhow::Result<Option<Setup>> {
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE s.agent_id = $1 AND s.state = 'confirmed' \
             ORDER BY s.begun_at DESC, s.setup_id DESC LIMIT 1"
        )))
        .bind(agent)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.as_ref().map(setup_of))
    }

    /// The setup `setup_id` names, or `None`.
    pub async fn setup(&self, setup_id: &str) -> anyhow::Result<Option<Setup>> {
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE s.setup_id = $1"
        )))
        .bind(setup_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.as_ref().map(setup_of))
    }

    /// **An admin's new setup of `name`**, already held to the start page's
    /// rule. Refused where an open setup holds the name, the one-open index
    /// deciding under concurrency.
    pub async fn begin_setup(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        setup_id: &str,
        name: &str,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        // **The Pair page's checkbox starts checked** (the operator's
        // ruling of 2026-11-24): a new setup names the box a virtual
        // machine. The column's default, a merged migration's, is not
        // edited, and a setup saved unchecked keeps its value.
        let written = sqlx::query(
            "INSERT INTO agent_setup (setup_id, name, begun_by, virtual_machine) \
             VALUES ($1, $2, $3, TRUE) \
             ON CONFLICT (name) WHERE state = 'open' DO NOTHING",
        )
        .bind(setup_id)
        .bind(name)
        .bind(admin)
        .execute(&mut *tx)
        .await?;
        if written.rows_affected() != 1 {
            return Ok(Err(Refusal::SetupNameHeld(name.to_owned())));
        }
        commit_with_outcome(tx, "setup begin", self, first).await?;
        Ok(Ok(()))
    }

    /// **The Pair page's checkbox**, over the open setup read at
    /// `version`. Stale where the row is not what the page read.
    pub async fn setup_machine(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        setup_id: &str,
        virtual_machine: bool,
        version: i64,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        let written = sqlx::query(
            "UPDATE agent_setup SET virtual_machine = $1, version = version + 1 \
             WHERE setup_id = $2 AND version = $3 AND state = 'open'",
        )
        .bind(virtual_machine)
        .bind(setup_id)
        .bind(version)
        .execute(&mut *tx)
        .await?;
        if written.rows_affected() != 1 {
            return Ok(Err(Refusal::Stale));
        }
        commit_with_outcome(tx, "setup pairing", self, first).await?;
        Ok(Ok(()))
    }
}

/// **The placement page's three fields** (Spec 6.2), each already held to
/// its source: the context length to the decoder's maximum, the devices to
/// the survey's cards, ascending. A field the page holds is none.
pub struct Placement<'a> {
    pub context_length: Option<i64>,
    pub turn_context: &'a str,
    pub devices: Option<&'a [i32]>,
}

impl Store {
    /// **The placement page's save** (Spec 6.2), over the open setup read
    /// at `version`: the three fields written as the page holds them, a
    /// held one none. Stale where the row is not what the page read.
    pub async fn setup_placement(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        setup_id: &str,
        version: i64,
        placement: &Placement<'_>,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        let written = sqlx::query(
            "UPDATE agent_setup SET context_length = $1, turn_context = $2, devices = $3, \
             version = version + 1 WHERE setup_id = $4 AND version = $5 AND state = 'open'",
        )
        .bind(placement.context_length)
        .bind(placement.turn_context)
        .bind(placement.devices)
        .bind(setup_id)
        .bind(version)
        .execute(&mut *tx)
        .await?;
        if written.rows_affected() != 1 {
            return Ok(Err(Refusal::Stale));
        }
        commit_with_outcome(tx, "setup placement", self, first).await?;
        Ok(Ok(()))
    }
}

/// **A model role's row** (Spec 6.2), as the pages read it.
#[derive(Debug, Clone)]
pub struct SetupModel {
    /// `decoder` or `adapter`.
    pub role: String,
    pub repository: String,
    pub commit: String,
    /// The choice, named by its first part's path.
    pub choice: String,
    pub pull_id: String,
    /// The pull's state: `running`, `verified`, `failed` or `cancelled`.
    pub pull_state: String,
    /// The adapter's scale, and the decoder's none.
    pub scale: Option<f64>,
    /// The facts read from the choice's header.
    pub header: serde_json::Value,
    /// The name of the person who picked.
    pub picked_by: String,
    pub picked_at: DateTime<Utc>,
}

/// **A pick**, every member resolved: the role, the choice and its parts as
/// Hugging Face's listing gave them at the commit, the header's facts, the
/// adapter's scale, and the pull it asks.
pub struct Pick<'a> {
    pub role: &'a str,
    pub repository: &'a RepoId,
    pub commit: &'a str,
    pub choice: &'a str,
    pub scale: Option<f64>,
    pub header: &'a serde_json::Value,
    pub pull_id: &'a str,
    /// The account the pull runs through, where one is connected.
    pub account: Option<&'a str>,
    /// The choice's parts, in split order.
    pub parts: &'a [RepoFile],
}

/// **A decoder picked before**, with the pull that verified its files.
pub type CachedDecoder = CachedAdapter;

/// **An adapter picked before for a base**, as a setup's row or a
/// confirmed tuple holds it, with the pull that verified its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedAdapter {
    pub repository: String,
    pub commit: String,
    pub choice: String,
    pub pull_id: String,
}

impl Store {
    /// **The adapters picked before for the base `repository`, `commit`,
    /// `choice`** (the operator's words of 2026-11-29: "we should be caching
    /// that with the model as a potential LoRA that it could be deployed
    /// with if chosen"): every adapter of a setup picked with that base as
    /// its decoder (migration `0038`), its pull verified, and every adapter of a confirmed tuple whose
    /// decoder is that base, each choice once, by repository, commit and
    /// choice. Whether its files still stand in the cache is the caller's
    /// to read.
    pub async fn cached_adapters(
        &self,
        repository: &str,
        commit: &str,
        choice: &str,
    ) -> anyhow::Result<Vec<CachedAdapter>> {
        let rows = sqlx::query(
            "SELECT DISTINCT ON (repository, commit_id, choice) repository, commit_id, choice, pull_id \
             FROM ( \
               SELECT a.repository, a.commit_id, a.choice, a.pull_id \
               FROM agent_setup_model a \
               JOIN model_pull p ON p.pull_id = a.pull_id AND p.state = 'verified' \
               WHERE a.role = 'adapter' \
                 AND a.base_repository = $1 AND a.base_commit = $2 AND a.base_choice = $3 \
               UNION ALL \
               SELECT t.adapter_repository, t.adapter_commit, t.adapter_choice, t.adapter_pull \
               FROM deployment_tuple t \
               WHERE t.adapter_pull IS NOT NULL \
                 AND t.decoder_repository = $1 AND t.decoder_commit = $2 AND t.decoder_choice = $3 \
             ) held \
             ORDER BY repository, commit_id, choice, pull_id",
        )
        .bind(repository)
        .bind(commit)
        .bind(choice)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| CachedAdapter {
                repository: r.get("repository"),
                commit: r.get("commit_id"),
                choice: r.get("choice"),
                pull_id: r.get("pull_id"),
            })
            .collect())
    }

    /// **The decoders picked before** (Spec 6.6), in any setup, each choice
    /// once with its header's facts, its pull verified. Whether its files
    /// still stand in the cache is the caller's to read.
    pub async fn cached_decoders(&self) -> anyhow::Result<Vec<(CachedDecoder, serde_json::Value)>> {
        let rows = sqlx::query(
            "SELECT DISTINCT ON (m.repository, m.commit_id, m.choice) \
             m.repository, m.commit_id, m.choice, m.pull_id, m.header \
             FROM agent_setup_model m \
             JOIN model_pull p ON p.pull_id = m.pull_id AND p.state = 'verified' \
             WHERE m.role = 'decoder' \
             ORDER BY m.repository, m.commit_id, m.choice, m.picked_at DESC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| {
                (
                    CachedDecoder {
                        repository: r.get("repository"),
                        commit: r.get("commit_id"),
                        choice: r.get("choice"),
                        pull_id: r.get("pull_id"),
                    },
                    r.get("header"),
                )
            })
            .collect())
    }

    /// **A setup's model roles**, the decoder first.
    pub async fn setup_models(&self, setup_id: &str) -> anyhow::Result<Vec<SetupModel>> {
        let rows = sqlx::query(
            "SELECT m.role, m.repository, m.commit_id, m.choice, m.pull_id, \
             mp.state AS pull_state, m.scale, m.header, p.name AS picked_by, m.picked_at \
             FROM agent_setup_model m JOIN person p ON p.person_id = m.picked_by \
             JOIN model_pull mp ON mp.pull_id = m.pull_id \
             WHERE m.setup_id = $1 ORDER BY m.role = 'adapter', m.role",
        )
        .bind(setup_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| SetupModel {
                role: r.get("role"),
                repository: r.get("repository"),
                commit: r.get("commit_id"),
                choice: r.get("choice"),
                pull_id: r.get("pull_id"),
                pull_state: r.get("pull_state"),
                scale: r.get("scale"),
                header: r.get("header"),
                picked_by: r.get("picked_by"),
                picked_at: r.get("picked_at"),
            })
            .collect())
    }

    /// **An admin's pick** (Spec 6.2), in one transaction under the
    /// identity exclusion: the setup's version checked and moved, the pull's
    /// rows written queued (refused where the queue holds its most), and
    /// the role's row written or, for a role the setup holds, replaced, the
    /// earlier pick's files staying in the cache. **The pull a re-pick
    /// replaces is cancelled** where it still waits or runs and no other
    /// setup's role names it (the Planner's reading of 2026-11-29), so it
    /// holds no slot and counts toward no bound; the caller tells the
    /// puller. Refused where the setup was written since the page read it,
    /// or is confirmed.
    pub async fn setup_pick(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        setup_id: &str,
        version: i64,
        pick: &Pick<'_>,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        let written = sqlx::query(
            "UPDATE agent_setup SET version = version + 1 \
             WHERE setup_id = $1 AND version = $2 AND state = 'open'",
        )
        .bind(setup_id)
        .bind(version)
        .execute(&mut *tx)
        .await?;
        if written.rows_affected() != 1 {
            return Ok(Err(Refusal::Stale));
        }
        sqlx::query(
            "UPDATE model_pull SET state = 'cancelled', finished_at = now(), cancelled_by = $3, \
             waiting_for = NULL \
             WHERE state IN ('queued', 'running') \
             AND pull_id = (SELECT pull_id FROM agent_setup_model WHERE setup_id = $1 AND role = $2) \
             AND NOT EXISTS (SELECT 1 FROM agent_setup_model o \
               WHERE o.pull_id = model_pull.pull_id AND (o.setup_id, o.role) <> ($1, $2))",
        )
        .bind(setup_id)
        .bind(pick.role)
        .bind(admin)
        .execute(&mut *tx)
        .await?;
        if let Err(refusal) = insert_pull(
            &mut tx,
            admin,
            pick.pull_id,
            pick.repository,
            pick.commit,
            pick.account,
            pick.parts,
        )
        .await?
        {
            return Ok(Err(refusal));
        }
        sqlx::query(
            // **An adapter names the base it was picked with** (migration
            // `0038`), the setup's decoder as it stands in this
            // transaction, so a decoder re-pick never offers it for another.
            "INSERT INTO agent_setup_model \
             (setup_id, role, repository, commit_id, choice, pull_id, scale, header, picked_by, \
              base_repository, base_commit, base_choice) \
             SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, \
              d.repository, d.commit_id, d.choice \
             FROM (SELECT 1) one LEFT JOIN agent_setup_model d \
              ON d.setup_id = $1 AND d.role = 'decoder' AND $2 = 'adapter' \
             ON CONFLICT (setup_id, role) DO UPDATE SET repository = EXCLUDED.repository, \
             commit_id = EXCLUDED.commit_id, choice = EXCLUDED.choice, \
             pull_id = EXCLUDED.pull_id, scale = EXCLUDED.scale, header = EXCLUDED.header, \
             picked_by = EXCLUDED.picked_by, picked_at = now(), \
             base_repository = EXCLUDED.base_repository, base_commit = EXCLUDED.base_commit, \
             base_choice = EXCLUDED.base_choice",
        )
        .bind(setup_id)
        .bind(pick.role)
        .bind(pick.repository.to_string())
        .bind(pick.commit)
        .bind(pick.choice)
        .bind(pick.pull_id)
        .bind(pick.scale)
        .bind(pick.header)
        .bind(admin)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, "setup pick", self, first).await?;
        Ok(Ok(()))
    }

    /// **An admin's drop of the adapter's pick** (Spec 6.2), in one
    /// transaction under the identity exclusion: the setup's version checked
    /// and moved and the adapter's row removed, so the setup confirms a
    /// tuple with none. Its pull is left as it stands, a running one running
    /// on, and its files stay in the cache. Refused where the setup was
    /// written since the page read it, or is confirmed, and where it holds
    /// no adapter's pick.
    pub async fn setup_drop_adapter(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        setup_id: &str,
        version: i64,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        let written = sqlx::query(
            "UPDATE agent_setup SET version = version + 1 \
             WHERE setup_id = $1 AND version = $2 AND state = 'open'",
        )
        .bind(setup_id)
        .bind(version)
        .execute(&mut *tx)
        .await?;
        if written.rows_affected() != 1 {
            return Ok(Err(Refusal::Stale));
        }
        let dropped =
            sqlx::query("DELETE FROM agent_setup_model WHERE setup_id = $1 AND role = 'adapter'")
                .bind(setup_id)
                .execute(&mut *tx)
                .await?;
        if dropped.rows_affected() != 1 {
            return Ok(Err(Refusal::NoAdapterPicked));
        }
        commit_with_outcome(tx, "setup drop", self, first).await?;
        Ok(Ok(()))
    }
}

/// **Misses that close the code field** (Spec 8.2): five on one setup.
pub const CODE_MISSES: i16 = 5;

/// **How long five misses close the field** (Spec 8.2): ten minutes from
/// the fifth, the life of a waiting connection.
pub const CODE_CLOSED_SECS: i64 = 600;

/// **The code field as an entry finds it under the setup row's lock**
/// (Spec 8.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The setup has left its pairing step: confirmed, or its pairing
    /// linked.
    NotInStep,
    /// Five misses closed the field, and its ten minutes have not passed.
    Closed,
    Open,
}

/// **The code field's exclusion** (Spec 8.2): the setup row held `FOR
/// UPDATE` in a transaction of its own from the field's check through the
/// comparison to the miss's count, so entries for one setup are compared
/// one at a time, each against the field as the last left it, and none
/// compares once five misses have closed it. A row lock rather than a
/// lock in memory, so two console processes on one store hold it alike.
/// The comparison between the check and the count reads no store: a
/// waiting connection writes nothing before its code matches.
pub struct FieldLock {
    tx: sqlx::Transaction<'static, sqlx::Postgres>,
    setup_id: String,
}

impl Store {
    /// **The setup's code field, locked** (Spec 8.2): the row taken `FOR
    /// UPDATE`, then its field read under the lock against the store's clock
    /// at that read. **A read in the locking statement would be taken before
    /// its wait**, since the store computes a locking select's columns before
    /// it waits for the row, and `now()` is the transaction's start, so a
    /// closure that ended while the entry waited would read as standing. An
    /// unknown setup reads as out of its pairing step.
    pub async fn code_field(&self, setup_id: &str) -> anyhow::Result<(FieldLock, Field)> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT 1 FROM agent_setup WHERE setup_id = $1 FOR UPDATE")
            .bind(setup_id)
            .execute(&mut *tx)
            .await?;
        let row = sqlx::query(
            "SELECT state = 'open' AND agent_id IS NULL AS in_step, \
             COALESCE(code_closed_until > clock_timestamp(), false) AS closed \
             FROM agent_setup WHERE setup_id = $1",
        )
        .bind(setup_id)
        .fetch_optional(&mut *tx)
        .await?;
        let field = match row {
            Some(row) if !row.get::<bool, _>("in_step") => Field::NotInStep,
            None => Field::NotInStep,
            Some(row) if row.get::<bool, _>("closed") => Field::Closed,
            Some(_) => Field::Open,
        };
        Ok((
            FieldLock {
                tx,
                setup_id: setup_id.to_owned(),
            },
            field,
        ))
    }
}

impl FieldLock {
    /// **One miss of the code field** (Spec 8.2), counted under the lock and
    /// committed, kept on the setup row so a restart does not reset it: the
    /// fifth closes the field for ten minutes from the store's clock at the
    /// miss, never from the transaction's start, which is before the lock's
    /// wait and the comparison, and starts the count again.
    /// Answers whether this miss closed it. Not the operator's content, so
    /// the setup's version stands.
    pub async fn missed(mut self) -> anyhow::Result<bool> {
        let closed: Option<bool> = sqlx::query_scalar(
            "UPDATE agent_setup SET \
               code_misses = CASE WHEN code_misses + 1 >= $2 THEN 0 ELSE code_misses + 1 END, \
               code_closed_until = CASE WHEN code_misses + 1 >= $2 \
                 THEN clock_timestamp() + make_interval(secs => $3) ELSE code_closed_until END \
             WHERE setup_id = $1 AND state = 'open' \
             RETURNING code_misses = 0",
        )
        .bind(&self.setup_id)
        .bind(CODE_MISSES)
        .bind(CODE_CLOSED_SECS as f64)
        .fetch_optional(&mut *self.tx)
        .await?;
        self.tx.commit().await?;
        Ok(closed.unwrap_or(false))
    }

    /// The lock given back with nothing written: a match, or a field not
    /// open.
    pub async fn release(self) -> anyhow::Result<()> {
        self.tx.rollback().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::agent_name;

    /// **One case per clause of the start page's rule**, each refused, and
    /// the bounds' own lengths kept. The store-backed walk is in
    /// `src/setup_tests.rs`.
    #[test]
    fn the_rule_refuses_each_clause_and_keeps_its_bounds() {
        for refused in [
            "",
            "Ada",
            "ad-a",
            "ad_a",
            "1ada",
            "a",
            "abcdefghijklmnopq",
            "gatecon",
            "admincon",
            "admin",
            "admins",
            "adminx7",
            "stack",
            "ad a",
            "ad\u{e9}",
        ] {
            assert!(agent_name(refused).is_err(), "{refused:?} is refused");
        }
        for kept in [
            "ab",
            "abcdefghijklmnop",
            "ada7",
            "gatecon2",
            "xadmin",
            "adamin",
            "stacks",
        ] {
            assert_eq!(agent_name(kept), Ok(kept));
        }
    }
}
