//! **The identity rows and the identity exclusion** (Spec 2.13,
//! `docs/project/design-2026-10-07-iam.md` sections 6 to 10): persons,
//! their enrollment tokens and passkeys, the roles and the grants, as the
//! host's identity commands write them (`src/host.rs`).
//!
//! **Every identity write runs under the identity exclusion**: one
//! transaction-level advisory lock on a key of its own, taken exclusively by
//! each write before it reads what it checks, so two writes never interleave
//! and a rule counted under it, the last enabled admin above all, cannot be
//! raced. The shared form, which every authorized act takes, is the
//! authorization pull request's.
//!
//! **No secret is stored**: a token is printed once and kept as its digest.

pub use crate::link::names::{hex, is_agent_id};
use crate::store::Store;
use crate::store::key::shaped;
use caseless::Caseless;
use sha2::{Digest, Sha256};
use sqlx::{Postgres, Row, Transaction};
use unicode_normalization::UnicodeNormalization;

/// The identity exclusion's advisory key, beside the listener's and the
/// authority's: one key for every identity write in the store. The
/// per-act outcome locks take the two-key form under their own class
/// (`store::commit::OUTCOME_LOCK_CLASS`), a keyspace apart from these.
pub const IDENTITY_LOCK_KEY: i64 = i64::from_be_bytes(*b"weaverid");

/// **A role's verbs are drawn from this vocabulary alone**: the verbs a box
/// rule may grant (Spec 7.2), `turn`, the loop's two lines at the operator
/// contract's version 2 (Spec 7.4; migration `0041`), and the prompt's
/// three lines at its version 4 (Spec 7.5; migration `0051`), the
/// model's check at its version 5 (Spec 7.6; migration `0066`), the
/// move's two lines at its version 8 (Spec 7.9; migration `0073`), and a
/// held turn's two answers at its version 9 (the contract's section 8.17;
/// migration `0076`), and the faces' three lines at its versions 9 and 10
/// (its sections 8.18, 8.19 and 8.9; migration `0079`), and a replay at its
/// version 13 (its section 8.21; migration `0093`), and what the agent keeps
/// at its version 14 (its section 8.22; migration `0098`).
pub const VOCABULARY: [&str; 24] = [
    "show",
    "validate",
    "load",
    "unload",
    "stop",
    "save-point",
    "restore",
    "force-unload",
    "turn",
    "install-loop",
    "read-loop",
    "seed",
    "read-prompt",
    "list-save-points",
    "check-model",
    "lay-schema",
    "install-state",
    "release-turn",
    "refuse-turn",
    "install-tables",
    "set-conversation",
    "remove-loop",
    "replay",
    "keep-save-points",
];

/// **A held turn's two answers** (the operator contract's section 8.17):
/// in the vocabulary and the `operator` role, never `observer`'s, since an
/// answer lets a held turn go on to the dialer or refuses it; asked only
/// by the `held_turn` frame of a connection that stated `hold`, never
/// among the agent page's plain lifecycle forms.
pub const HOLD_LINES: [&str; 2] = ["release-turn", "refuse-turn"];

/// **The faces' three lines** (the operator contract's sections 8.18, 8.19
/// and 8.9; migration `0079`): the tables installed alone and a channel's
/// conversation at its version 9, and a loop's removal at its version 10.
/// In the vocabulary and the `operator` role, never `observer`'s, since
/// each changes what the agent holds or what its next turn reads; each
/// asked only by a frame of its own, of a connection that stated `hold`,
/// or `named` for the removal, never among the agent page's plain
/// lifecycle forms.
pub const FACE_LINES: [&str; 3] = ["install-tables", "set-conversation", "remove-loop"];

/// **A replay** (Spec 7.16; migration `0093`): in the vocabulary and the
/// `operator` role, never `observer`'s, since it takes the agent's cards while
/// the agent is down; asked only by its own frame, of a connection that stated
/// `replay`, never among the agent page's plain lifecycle forms.
pub const REPLAY_LINES: [&str; 1] = ["replay"];

/// **What the agent keeps of its save points** (Spec 7.13; migration `0098`):
/// in the vocabulary and the `operator` role, never `observer`'s, since a
/// smaller number lets the agent remove save points; asked only by its own
/// frame, of a connection that stated `keep`, never among the agent page's
/// plain lifecycle forms.
pub const KEEP_LINES: [&str; 1] = ["keep-save-points"];

/// **The model's check** (Spec 7.6, 6.2): in the vocabulary and the
/// `operator` role, and asked only from Confirm's pane once the setup is
/// confirmed, by a `verb` frame of a connection that stated `check`; never
/// among the agent page's plain lifecycle forms.
pub const CHECK_LINES: [&str; 1] = ["check-model"];

/// **The move's two lines** (Spec 7.9): in the vocabulary and the
/// `operator` role, and asked only from the Prepare state page's Move pane
/// and the schema's column, by
/// frames of their own carrying the schema file or the state, of a
/// connection that stated `move`; never among the agent page's plain
/// lifecycle forms.
pub const MOVE_LINES: [&str; 2] = ["lay-schema", "install-state"];

/// **The prompt's three lines** (Spec 7.5): in the vocabulary and the
/// roles, and asked only from the Loop page, `seed` and `read-prompt` by
/// frames of their own carrying the prompt or reading it back, and
/// `list-save-points` in a `verb` frame whose answer is read as a listing;
/// never among the agent page's plain lifecycle forms. A named restore runs
/// the `restore` line, a lifecycle verb already.
pub const PROMPT_LINES: [&str; 3] = ["seed", "read-prompt", "list-save-points"];

/// **The loop's two lines** (Spec 7.4): in the vocabulary and the roles,
/// and asked by frames of their own carrying the wire file or reading it
/// back, never as a plain lifecycle verb.
pub const LOOP_LINES: [&str; 2] = ["install-loop", "read-loop"];

/// **An enrollment token's lifetime never exceeds seven days** (design
/// section 7), refused at the config's load and at every issue.
pub const TOKEN_LIFETIME_MAX_HOURS: u32 = 7 * 24;

/// **A sign-in token lives ten minutes unless the host's command says
/// otherwise** (Spec 2.13): it is redeemed by a person beside the host that
/// printed it, and a short life leaves a lost one little time.
pub const SIGN_IN_TOKEN_MINUTES: u32 = 10;

/// **The longest a sign-in token may live**: an hour, held by the store too
/// (migration `0022`).
pub const SIGN_IN_TOKEN_MAX_MINUTES: u32 = 60;

/// The most bytes a name may run to, the store's key bound.
pub const NAME_BOUND: usize = 1024;

/// **Whether `spec` is a person's identity**: exactly `pe-` and sixteen
/// lowercase hex, as an agent's is read. Anything else is a name.
///
/// **An identity a request submits is parsed into its exact shape at the
/// surface's boundary, before any record**, by these four helpers, one per
/// kind: a malformed one is refused there as the ask's fault and written
/// nowhere, so a request's text never becomes an audit target, and the
/// audit, which checks every target by its kind (0018), never turns an
/// ordinary malformed request into the server's failure. A well-shaped
/// identity naming nothing goes on to the store, which answers that no such
/// row stands.
pub fn is_person_id(spec: &str) -> bool {
    shaped("pe-", spec)
}

/// Whether `spec` is a passkey's identity: exactly `pk-` and sixteen
/// lowercase hex.
pub fn is_passkey_id(spec: &str) -> bool {
    shaped("pk-", spec)
}

/// Whether `spec` is a grant's identity: exactly `gr-` and sixteen
/// lowercase hex.
pub fn is_grant_id(spec: &str) -> bool {
    shaped("gr-", spec)
}

/// Whether `spec` is a Claude Code turn's identity: exactly `ct-` and
/// sixteen lowercase hex (Spec 2.16).
pub fn is_turn_id(spec: &str) -> bool {
    shaped("ct-", spec)
}

/// Whether `spec` is a model pull's identity: exactly `mp-` and sixteen
/// lowercase hex (Spec 2.15).
pub fn is_pull_id(spec: &str) -> bool {
    shaped("mp-", spec)
}

/// Whether `spec` is a program's identity: exactly `pg-` and sixteen
/// lowercase hex (Spec 2.18).
pub fn is_program_id(spec: &str) -> bool {
    shaped("pg-", spec)
}

/// Whether `spec` is an agent setup's identity: exactly `st-` and sixteen
/// lowercase hex (Spec 6.2).
pub fn is_setup_id(spec: &str) -> bool {
    shaped("st-", spec)
}

/// Whether `spec` is a deployment tuple's identity: exactly `dt-` and
/// sixteen lowercase hex (Spec 6.2).
pub fn is_tuple_id(spec: &str) -> bool {
    shaped("dt-", spec)
}

/// Whether `spec` is an operator's SSH public key's identity: exactly `sk-`
/// and sixteen lowercase hex (Spec 6.2).
pub fn is_ssh_key_id(spec: &str) -> bool {
    shaped("sk-", spec)
}

/// **A name as given, trimmed of surrounding white space**, or why it is
/// refused: empty, past the bound, holding a NUL, which the store refuses
/// in text, or **of an identity's own shape**, which would shadow the
/// person whose identity it spells wherever a person is named.
pub fn given_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if is_person_id(name) {
        return Err(format!(
            "{name} is a person's identity in shape, and a name never takes one, so no name shadows an identity"
        ));
    }
    if name.is_empty() {
        return Err("a person's name is empty".into());
    }
    if name.len() > NAME_BOUND {
        return Err(format!(
            "a person's name runs past {NAME_BOUND} bytes ({})",
            name.len()
        ));
    }
    if name.contains('\0') {
        return Err("a person's name holds a NUL byte, which the store refuses".into());
    }
    Ok(name.to_owned())
}

/// **A name's canonical form** (design section 6): Unicode's compatibility
/// caseless form of the Unicode Standard section 3.13, D146,
/// `NFKD(casefold(NFKD(casefold(NFD(name)))))`, with the full case folding,
/// on the name trimmed of surrounding white space. Two names are one where
/// their forms are equal, so a case, width or composition variant of a name
/// is the same name.
pub fn name_key(name: &str) -> String {
    name.trim()
        .chars()
        .nfd()
        .default_case_fold()
        .nfkd()
        .default_case_fold()
        .nfkd()
        .collect()
}

/// **A name a sign-in gives, in its canonical form**, or `None` where it is
/// past [`NAME_BOUND`] or holds a NUL, as [`given_name`] refuses one. A
/// stranger may post any name, so its length is read before it is unfolded:
/// a name typed as the store holds it always passes, and a longer spelling
/// of one near the bound does not.
pub fn asked_name_key(name: &str) -> Option<String> {
    let name = name.trim();
    (name.len() <= NAME_BOUND && !name.contains('\0')).then(|| name_key(name))
}

/// **A bearer the server issues**: 32 bytes from the operating system's
/// cryptographic random source (design section 6), never derived from a
/// counter, a time or a row's identity.
pub fn bearer() -> [u8; 32] {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the operating system's random source answers");
    bytes
}

/// A bearer's digest, the one form the store keeps.
pub fn digest(bearer: &str) -> String {
    hex(&Sha256::digest(bearer.as_bytes()))
}

/// **An enrollment token as issued**: its value, printed once and never
/// stored, and when it expires.
#[derive(Debug, Clone)]
pub struct IssuedToken {
    pub value: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

/// A person as the commands read them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub person_id: String,
    pub name: String,
    pub enabled: bool,
}

/// **An author member, resolved** for a surface to render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Author {
    /// A person, by their identity, with their current name.
    Person { person_id: String, name: String },
    /// A name that resolves to no person: a claim written before persons
    /// stood, which reads as a claim.
    Claim(String),
    /// No author could be named when the row was written.
    Absent,
}

/// A role as the commands read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Role {
    pub name: String,
    pub scope: String,
    pub verbs: Vec<String>,
    /// The version read, which a write of the role carries (Spec 3.2).
    pub version: i64,
}

/// The ending an issued token gives the live token it replaces.
#[derive(Debug, Clone, Copy)]
pub enum Supersedes {
    /// A newer token issued for the person.
    Issue,
    /// The host reset.
    Reset,
}

/// **What makes a token redeemable**, over `enrollment_token t` joined to
/// `person p`: unexpired and not ended, its person enabled and holding no
/// passkey. One definition, read at a ceremony's start and again under the
/// exclusion at its finish.
const REDEEMABLE: &str = "t.ended_at IS NULL AND t.expires_at > now() AND p.enabled \
     AND NOT EXISTS (SELECT 1 FROM passkey k WHERE k.person_id = t.person_id)";

/// **One of a person's own passkeys**, as their page shows it.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct OwnPasskey {
    pub passkey_id: String,
    pub label: Option<String>,
    pub added_at: chrono::DateTime<chrono::Utc>,
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// **What an addition came to.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    /// The passkey is inserted.
    Inserted,
    /// The session that asked no longer stands, or the passkey whose
    /// assertion earned the grant was removed. Nothing was written.
    AuthorityGone,
    /// Another passkey holds the credential ID. Nothing was written.
    CredentialHeld,
}

/// **What a removal came to.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removed {
    /// The passkey is removed.
    Removed,
    /// The passkey is not the person's, or no longer stands.
    NotTheirs,
    /// It is the person's last, which is never removed.
    Last,
    /// The session that asked no longer stands. Nothing was written.
    AuthorityGone,
}

/// **The rule for every write a session authorizes** (Spec 2.13): inside
/// the write's own transaction, under the identity exclusion, the session is
/// re-checked as standing (open, its person enabled, and where a passkey
/// opened it, that passkey still the person's), so a disable, a removal or a
/// host reset committed after the request read its session refuses the write
/// rather than landing beneath it. **A session a sign-in token opened names
/// no passkey** (migration `0022` holds the method and the passkey as one
/// fact), so it stands on its person and its close alone.
pub async fn session_stands(
    tx: &mut Transaction<'_, Postgres>,
    session_id: i64,
    person_id: &str,
) -> anyhow::Result<bool> {
    let standing: Option<i32> = sqlx::query_scalar(
        "SELECT 1 FROM session s \
         JOIN person p ON p.person_id = s.person_id \
         WHERE s.session_id = $1 AND s.person_id = $2 AND s.closed_at IS NULL AND p.enabled \
         AND (s.passkey_id IS NULL OR EXISTS (SELECT 1 FROM passkey k \
           WHERE k.passkey_id = s.passkey_id AND k.person_id = s.person_id))",
    )
    .bind(session_id)
    .bind(person_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(standing.is_some())
}

/// **Whether the session stands and its person holds `operator` on the
/// agent**, in the write's own transaction.
pub async fn operates(
    tx: &mut Transaction<'_, Postgres>,
    session_id: i64,
    person_id: &str,
    agent: &super::AgentId,
) -> anyhow::Result<bool> {
    if !session_stands(tx, session_id, person_id).await? {
        return Ok(false);
    }
    let granted = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM role_grant WHERE person_id = $1 AND agent_id = $2 \
         AND role = 'operator' AND revoked_at IS NULL)",
    )
    .bind(person_id)
    .bind(agent.as_str())
    .fetch_one(&mut **tx)
    .await?;
    Ok(granted)
}

/// **A passkey that earned a write still stands**, its person's, read in
/// the write's transaction under the identity exclusion.
pub async fn passkey_stands(
    tx: &mut Transaction<'_, Postgres>,
    passkey_id: &str,
    person_id: &str,
) -> anyhow::Result<bool> {
    let standing: Option<i32> =
        sqlx::query_scalar("SELECT 1 FROM passkey WHERE passkey_id = $1 AND person_id = $2")
            .bind(passkey_id)
            .bind(person_id)
            .fetch_optional(&mut **tx)
            .await?;
    Ok(standing.is_some())
}

/// A hold after a removal's count, keyed by the passkey's identity, one of
/// a list so tests running at once each keep their own: the removal signals
/// `read` and waits on `release`, which lets a test start a second removal.
#[cfg(test)]
pub(crate) type RemoveHold = (
    String,
    std::sync::Arc<tokio::sync::Notify>,
    std::sync::Arc<tokio::sync::Notify>,
);

#[cfg(test)]
pub(crate) static REMOVE_HOLD: std::sync::Mutex<Vec<RemoveHold>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(test)]
async fn hold_after_the_count(passkey_id: &str) {
    let hold = {
        let mut holds = REMOVE_HOLD.lock().unwrap();
        holds
            .iter()
            .position(|(key, ..)| key == passkey_id)
            .map(|at| holds.remove(at))
    };
    if let Some((_, read, release)) = hold {
        read.notify_one();
        release.notified().await;
    }
}

/// **What a redemption came to.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redeemed {
    /// The passkey is enrolled and the token ended `redeemed`.
    Enrolled,
    /// The token no longer redeems: expired, ended, its person disabled or
    /// now holding a passkey. Nothing was written.
    TokenRefused,
    /// Another passkey holds the credential ID. Nothing was written.
    CredentialHeld,
}

impl Store {
    /// **A transaction holding the identity exclusion**, exclusively, until
    /// it commits or rolls back.
    pub async fn identity_transaction(&self) -> anyhow::Result<Transaction<'static, Postgres>> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(IDENTITY_LOCK_KEY)
            .execute(&mut *tx)
            .await?;
        Ok(tx)
    }

    /// **The person a token can enroll a passkey for**, by the token's
    /// digest: their identity and name, where the token is unexpired and
    /// has not ended, and its person is enabled and holds no passkey (Spec
    /// 2.13: a token registers a person's first passkey and nothing else).
    pub async fn redeemable(&self, token_digest: &str) -> anyhow::Result<Option<(String, String)>> {
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT p.person_id, p.name FROM enrollment_token t \
             JOIN person p ON p.person_id = t.person_id \
             WHERE t.token_digest = $1 AND {REDEEMABLE}"
        )))
        .bind(token_digest)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// **A token redeemed** (design section 7): in one transaction under the
    /// identity exclusion, the token checked again as [`Self::redeemable`]
    /// checks it and bound to the same person, the credential ID found held
    /// by no passkey, the passkey inserted under the identity `passkey_id`,
    /// and the token ended `redeemed`. A check that fails writes nothing.
    pub async fn redeem(
        &self,
        token_digest: &str,
        person_id: &str,
        passkey_id: &str,
        credential_id: &str,
        credential: &serde_json::Value,
        first: &str,
    ) -> anyhow::Result<Redeemed> {
        let mut tx = self.identity_transaction().await?;
        let still: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT p.person_id FROM enrollment_token t \
             JOIN person p ON p.person_id = t.person_id \
             WHERE t.token_digest = $1 AND t.person_id = $2 AND {REDEEMABLE}"
        )))
        .bind(token_digest)
        .bind(person_id)
        .fetch_optional(&mut *tx)
        .await?;
        if still.is_none() {
            return Ok(Redeemed::TokenRefused);
        }
        let held: Option<i32> =
            sqlx::query_scalar("SELECT 1 FROM passkey WHERE credential_id = $1")
                .bind(credential_id)
                .fetch_optional(&mut *tx)
                .await?;
        if held.is_some() {
            return Ok(Redeemed::CredentialHeld);
        }
        sqlx::query(
            "INSERT INTO passkey (passkey_id, credential_id, person_id, credential) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(passkey_id)
        .bind(credential_id)
        .bind(person_id)
        .bind(credential)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE enrollment_token SET ended_at = now(), ended = 'redeemed' \
             WHERE token_digest = $1 AND ended_at IS NULL",
        )
        .bind(token_digest)
        .execute(&mut *tx)
        .await?;
        crate::store::commit::commit_with_outcome(tx, "passkey enroll", self, first).await?;
        Ok(Redeemed::Enrolled)
    }

    /// **A person's own passkeys**, oldest first, for their page: the
    /// identity, the label, when each was added and last used.
    pub async fn own_passkeys(&self, person_id: &str) -> anyhow::Result<Vec<OwnPasskey>> {
        Ok(sqlx::query_as(
            "SELECT passkey_id, label, added_at, last_used_at FROM passkey \
             WHERE person_id = $1 ORDER BY added_at, passkey_id",
        )
        .bind(person_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// **A passkey added by its person** (design section 7), after the
    /// fresh assertion's grant was consumed: in one transaction under the
    /// identity exclusion, the person found enabled, the credential ID found
    /// held by no passkey, and the passkey inserted with its label. A check
    /// that fails writes nothing.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_passkey(
        &self,
        person_id: &str,
        session_id: i64,
        earned_by: &str,
        passkey_id: &str,
        credential_id: &str,
        credential: &serde_json::Value,
        label: Option<&str>,
        first: &str,
    ) -> anyhow::Result<Added> {
        let mut tx = self.identity_transaction().await?;
        if !session_stands(&mut tx, session_id, person_id).await?
            || !passkey_stands(&mut tx, earned_by, person_id).await?
        {
            return Ok(Added::AuthorityGone);
        }
        let held: Option<i32> =
            sqlx::query_scalar("SELECT 1 FROM passkey WHERE credential_id = $1")
                .bind(credential_id)
                .fetch_optional(&mut *tx)
                .await?;
        if held.is_some() {
            return Ok(Added::CredentialHeld);
        }
        sqlx::query(
            "INSERT INTO passkey (passkey_id, credential_id, person_id, credential, label) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(passkey_id)
        .bind(credential_id)
        .bind(person_id)
        .bind(credential)
        .bind(label)
        .execute(&mut *tx)
        .await?;
        crate::store::commit::commit_with_outcome(tx, "passkey add", self, first).await?;
        Ok(Added::Inserted)
    }

    /// **A passkey removed by its person, never their last** (design
    /// section 7): in one transaction under the identity exclusion, the
    /// passkey found theirs and their passkeys counted, so two concurrent
    /// removals of a person's last two cannot both land. Every session
    /// opened with it ends at its next use, the session's own check seeing
    /// the passkey gone; nothing here writes a session.
    pub async fn remove_passkey(
        &self,
        person_id: &str,
        session_id: i64,
        passkey_id: &str,
        first: &str,
    ) -> anyhow::Result<Removed> {
        let mut tx = self.identity_transaction().await?;
        if !session_stands(&mut tx, session_id, person_id).await? {
            return Ok(Removed::AuthorityGone);
        }
        let held: i64 = sqlx::query_scalar("SELECT count(*) FROM passkey WHERE person_id = $1")
            .bind(person_id)
            .fetch_one(&mut *tx)
            .await?;
        let theirs: Option<i32> =
            sqlx::query_scalar("SELECT 1 FROM passkey WHERE passkey_id = $1 AND person_id = $2")
                .bind(passkey_id)
                .bind(person_id)
                .fetch_optional(&mut *tx)
                .await?;
        #[cfg(test)]
        hold_after_the_count(passkey_id).await;
        if theirs.is_none() {
            return Ok(Removed::NotTheirs);
        }
        if held <= 1 {
            return Ok(Removed::Last);
        }
        sqlx::query("DELETE FROM passkey WHERE passkey_id = $1 AND person_id = $2")
            .bind(passkey_id)
            .bind(person_id)
            .execute(&mut *tx)
            .await?;
        crate::store::commit::commit_with_outcome(tx, "passkey remove", self, first).await?;
        Ok(Removed::Removed)
    }

    /// A new key of `kind`, minted by the store and written nowhere yet.
    pub async fn mint_key(&self, kind: &str) -> anyhow::Result<String> {
        Ok(sqlx::query_scalar("SELECT weaver_key($1)")
            .bind(kind)
            .fetch_one(&self.pool)
            .await?)
    }

    /// The person `spec` names: their identity (`pe-`), or their name in
    /// its canonical form.
    pub async fn person(&self, spec: &str) -> anyhow::Result<Option<Person>> {
        let row = if is_person_id(spec) {
            sqlx::query("SELECT person_id, name, enabled FROM person WHERE person_id = $1")
                .bind(spec)
                .fetch_optional(&self.pool)
                .await?
        } else {
            sqlx::query("SELECT person_id, name, enabled FROM person WHERE name_key = $1")
                .bind(name_key(spec))
                .fetch_optional(&self.pool)
                .await?
        };
        Ok(row.map(|r| Person {
            person_id: r.get("person_id"),
            name: r.get("name"),
            enabled: r.get("enabled"),
        }))
    }

    /// The role named `name`.
    /// **What an authored row's author member names**, as a surface renders
    /// it (Spec 3.2, design section 6): a person's identity resolves to the
    /// person's current name, since a person can be renamed and the member
    /// holds the identity; a member that resolves to no person is a claim
    /// written before persons stood, rendered as a claim; and a null names
    /// no author.
    pub async fn author(&self, member: Option<&str>) -> anyhow::Result<Author> {
        let Some(member) = member else {
            return Ok(Author::Absent);
        };
        if is_person_id(member)
            && let Some(name) =
                sqlx::query_scalar::<_, String>("SELECT name FROM person WHERE person_id = $1")
                    .bind(member)
                    .fetch_optional(&self.pool)
                    .await?
        {
            return Ok(Author::Person {
                person_id: member.to_owned(),
                name,
            });
        }
        Ok(Author::Claim(member.to_owned()))
    }

    pub async fn role(&self, name: &str) -> anyhow::Result<Option<Role>> {
        Ok(
            sqlx::query("SELECT name, scope, verbs, version FROM role WHERE name = $1")
                .bind(name)
                .fetch_optional(&self.pool)
                .await?
                .map(|r| Role {
                    name: r.get("name"),
                    scope: r.get("scope"),
                    verbs: r.get("verbs"),
                    version: r.get("version"),
                }),
        )
    }

    /// The live grant binding a person to a role on an agent, or
    /// server-wide where `agent` is `None`, with its version.
    pub async fn live_grant(
        &self,
        person: &str,
        role: &str,
        agent: Option<&str>,
    ) -> anyhow::Result<Option<(String, i64)>> {
        Ok(sqlx::query_as(
            "SELECT grant_id, version FROM role_grant WHERE person_id = $1 AND role = $2 \
             AND agent_id IS NOT DISTINCT FROM $3 AND revoked_at IS NULL",
        )
        .bind(person)
        .bind(role)
        .bind(agent)
        .fetch_optional(&self.pool)
        .await?)
    }
}

/// Whether a person row with this canonical name stands.
pub async fn name_taken(tx: &mut Transaction<'_, Postgres>, key: &str) -> anyhow::Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM person WHERE name_key = $1)")
            .bind(key)
            .fetch_one(&mut **tx)
            .await?,
    )
}

/// Write the person row.
pub async fn insert_person(
    tx: &mut Transaction<'_, Postgres>,
    person: &str,
    name: &str,
    author: Option<&str>,
) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO person (person_id, name, name_key, author) VALUES ($1, $2, $3, $4)")
        .bind(person)
        .bind(name)
        .bind(name_key(name))
        .bind(author)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Write a live grant.
pub async fn insert_grant(
    tx: &mut Transaction<'_, Postgres>,
    grant: &str,
    person: &str,
    role: &str,
    agent: Option<&str>,
    author: Option<&str>,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO role_grant (grant_id, person_id, role, agent_id, author) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(grant)
    .bind(person)
    .bind(role)
    .bind(agent)
    .bind(author)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Whether the person holds a passkey, read under the exclusion.
pub async fn holds_passkey(
    tx: &mut Transaction<'_, Postgres>,
    person: &str,
) -> anyhow::Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM passkey WHERE person_id = $1)")
            .bind(person)
            .fetch_one(&mut **tx)
            .await?,
    )
}

/// Clear the person's passkeys, answering how many there were.
pub async fn clear_passkeys(
    tx: &mut Transaction<'_, Postgres>,
    person: &str,
) -> anyhow::Result<u64> {
    Ok(sqlx::query("DELETE FROM passkey WHERE person_id = $1")
        .bind(person)
        .execute(&mut **tx)
        .await?
        .rows_affected())
}

/// **Issue an enrollment token** for the person: a fresh bearer, its digest
/// written beside its expiry, the person's earlier live token ended first,
/// and the value answered once, to be printed and never stored.
pub async fn issue_token(
    tx: &mut Transaction<'_, Postgres>,
    person: &str,
    hours: u32,
    supersedes: Supersedes,
) -> anyhow::Result<IssuedToken> {
    if hours == 0 || hours > TOKEN_LIFETIME_MAX_HOURS {
        anyhow::bail!(
            "an enrollment token lives between 1 and {TOKEN_LIFETIME_MAX_HOURS} hours, not {hours}"
        );
    }
    let ended = match supersedes {
        Supersedes::Issue => "superseded",
        Supersedes::Reset => "reset",
    };
    sqlx::query(
        "UPDATE enrollment_token SET ended_at = now(), ended = $2 \
         WHERE person_id = $1 AND ended_at IS NULL",
    )
    .bind(person)
    .bind(ended)
    .execute(&mut **tx)
    .await?;
    let value = hex(&bearer());
    let expires_at: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(
        "INSERT INTO enrollment_token (token_digest, person_id, expires_at) \
         VALUES ($1, $2, now() + make_interval(hours => $3)) RETURNING expires_at",
    )
    .bind(digest(&value))
    .bind(person)
    .bind(hours as i32)
    .fetch_one(&mut **tx)
    .await?;
    Ok(IssuedToken { value, expires_at })
}

/// **Issue a sign-in token** for the person (Spec 2.13): a fresh bearer,
/// its digest written beside its expiry, the person's earlier live sign-in
/// token ended `superseded` first, and the value answered once, to be
/// printed and never stored.
pub async fn issue_sign_in_token(
    tx: &mut Transaction<'_, Postgres>,
    person: &str,
    minutes: u32,
) -> anyhow::Result<IssuedToken> {
    if minutes == 0 || minutes > SIGN_IN_TOKEN_MAX_MINUTES {
        anyhow::bail!(
            "a sign-in token lives between 1 and {SIGN_IN_TOKEN_MAX_MINUTES} minutes, not {minutes}"
        );
    }
    sqlx::query(
        "UPDATE sign_in_token SET ended_at = now(), ended = 'superseded' \
         WHERE person_id = $1 AND ended_at IS NULL",
    )
    .bind(person)
    .execute(&mut **tx)
    .await?;
    let value = hex(&bearer());
    let expires_at: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(
        "INSERT INTO sign_in_token (token_digest, person_id, expires_at) \
         VALUES ($1, $2, now() + make_interval(mins => $3)) RETURNING expires_at",
    )
    .bind(digest(&value))
    .bind(person)
    .bind(minutes as i32)
    .fetch_one(&mut **tx)
    .await?;
    Ok(IssuedToken { value, expires_at })
}

/// **End every open session of the person** (Spec 2.8), answering how many
/// there were: by a disable and an enable, the host reset and the host's
/// `person end-sessions`. **The person's row is locked first**: an opening
/// holds it shared until its session lands (`surfaces::gate`), so one that
/// has begun is waited for and its session ended here. The lock is the one a
/// write to the row's own members takes, so a row that only names the person
/// waits on nothing. **The
/// clock is read at the write**, since such a session can be younger than
/// this transaction, whose own time would close it before it opened.
pub async fn end_sessions(tx: &mut Transaction<'_, Postgres>, person: &str) -> anyhow::Result<u64> {
    sqlx::query("SELECT 1 FROM person WHERE person_id = $1 FOR NO KEY UPDATE")
        .bind(person)
        .execute(&mut **tx)
        .await?;
    Ok(sqlx::query(
        "UPDATE session SET closed_at = clock_timestamp() \
         WHERE person_id = $1 AND closed_at IS NULL",
    )
    .bind(person)
    .execute(&mut **tx)
    .await?
    .rows_affected())
}

/// **End the person's live sign-in token**, if they hold one, for `ended`:
/// `revoked` by a disable, `reset` by the host reset.
pub async fn end_sign_in_token(
    tx: &mut Transaction<'_, Postgres>,
    person: &str,
    ended: &'static str,
) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE sign_in_token SET ended_at = now(), ended = $2 \
         WHERE person_id = $1 AND ended_at IS NULL",
    )
    .bind(person)
    .bind(ended)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// **Whether the person was ever issued a sign-in token** (Spec 2.13): such
/// a person may hold no passkey and still hold access, so an admin issues
/// them no enrollment token, which would let the admin enroll their own
/// authenticator onto that person. Read under the exclusion.
pub async fn ever_issued_sign_in_token(
    tx: &mut Transaction<'_, Postgres>,
    person: &str,
) -> anyhow::Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM sign_in_token WHERE person_id = $1)")
            .bind(person)
            .fetch_one(&mut **tx)
            .await?,
    )
}

/// **What makes a sign-in token redeemable**, over `sign_in_token t` joined
/// to `person p`: unexpired and not ended, its person enabled, and the name
/// given at sign-in the person's in its canonical form (`$2`). One
/// definition, read before the session's first record and again in its
/// opening's transaction.
pub(crate) const SIGN_IN_REDEEMABLE: &str = "t.ended_at IS NULL AND t.expires_at > now() \
     AND p.enabled AND p.name_key = $2";

impl Store {
    /// **The person a sign-in token can open a session for**, by the
    /// token's digest and the name given beside it: their identity, where
    /// the token is redeemable as [`SIGN_IN_REDEEMABLE`] says.
    pub async fn sign_in_token_person(
        &self,
        token_digest: &str,
        name_key: &str,
    ) -> anyhow::Result<Option<String>> {
        Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT p.person_id FROM sign_in_token t \
             JOIN person p ON p.person_id = t.person_id \
             WHERE t.token_digest = $1 AND {SIGN_IN_REDEEMABLE}"
        )))
        .bind(token_digest)
        .bind(name_key)
        .fetch_optional(&self.pool)
        .await?)
    }
}

/// **The enabled persons who would still hold a live admin grant** were the
/// grant `without` revoked, counted under the exclusion: the last-admin
/// rule refuses where this is zero.
pub async fn admins_remaining_without(
    tx: &mut Transaction<'_, Postgres>,
    without: &str,
) -> anyhow::Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(DISTINCT g.person_id) FROM role_grant g JOIN person p USING (person_id) \
         WHERE g.role = 'admin' AND g.revoked_at IS NULL AND p.enabled AND g.grant_id <> $1",
    )
    .bind(without)
    .fetch_one(&mut **tx)
    .await?)
}

/// Whether the grant is live, read under the exclusion.
pub async fn grant_is_live(
    tx: &mut Transaction<'_, Postgres>,
    grant: &str,
) -> anyhow::Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM role_grant WHERE grant_id = $1 AND revoked_at IS NULL)",
    )
    .bind(grant)
    .fetch_one(&mut **tx)
    .await?)
}

/// **Revoke a live grant, at the version read** (Spec 3.2): its row stands,
/// with when it was revoked and the version moved. `false` where no row
/// moved, a stale edit the caller refuses.
pub async fn revoke_grant(
    tx: &mut Transaction<'_, Postgres>,
    grant: &str,
    author: Option<&str>,
    version: i64,
) -> anyhow::Result<bool> {
    Ok(sqlx::query(
        "UPDATE role_grant SET revoked_at = now(), author = $2, version = version + 1 \
         WHERE grant_id = $1 AND revoked_at IS NULL AND version = $3",
    )
    .bind(grant)
    .bind(author)
    .bind(version)
    .execute(&mut **tx)
    .await?
    .rows_affected()
        == 1)
}

/// **Write a role's verbs, at the version read** (Spec 3.2), the version
/// moved. `false` where no row moved, a stale edit the caller refuses.
pub async fn set_role_verbs(
    tx: &mut Transaction<'_, Postgres>,
    role: &str,
    verbs: &[String],
    author: Option<&str>,
    version: i64,
) -> anyhow::Result<bool> {
    Ok(sqlx::query(
        "UPDATE role SET verbs = $2, author = $3, version = version + 1 \
         WHERE name = $1 AND version = $4",
    )
    .bind(role)
    .bind(verbs)
    .bind(author)
    .bind(version)
    .execute(&mut **tx)
    .await?
    .rows_affected()
        == 1)
}
