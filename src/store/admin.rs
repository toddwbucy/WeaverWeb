//! **An admin's writes to persons** (Spec 2.13; act 11, PR 5a): enrolling a
//! person, issuing a token, disabling, enabling and renaming, each through a
//! session whose person holds a live admin grant.
//!
//! **Each write re-checks its authority inside its own transaction**, under
//! the identity exclusion, before anything else: the session standing (open,
//! its person enabled, the passkey it was opened with still theirs) and its
//! person still holding a live admin grant. A revocation, a disable or a
//! removal committed after the request read its session refuses the write
//! rather than landing beneath it. The checks the host's commands make stand
//! here too: a name unique in its canonical form and never an identity's
//! shape, a token only for a person holding no passkey, the last enabled
//! admin never disabled, and an authored edit against a stale version
//! refused (Spec 3.2).

use sqlx::{Postgres, Transaction};

use crate::store::Store;
use crate::store::commit::commit_with_outcome;
use crate::store::identity::{self, IssuedToken, Supersedes, session_stands};
use crate::surfaces::gate::Session;

/// **Why an admin's write was refused.** Nothing was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The session no longer stands, or its person no longer holds a live
    /// admin grant.
    AuthorityGone,
    /// No such person.
    NoSuchPerson,
    /// The row moved since the page read it.
    Stale,
    /// The name is refused: empty, too long, or an identity's shape.
    Name(String),
    /// The name's canonical form is another person's.
    Taken(String),
    /// A token is issued only for a person holding no passkey.
    HoldsPasskey,
    /// A person ever issued a sign-in token takes an enrollment token from
    /// the host alone (Spec 2.13).
    SignsInByToken,
    /// The write would leave no enabled person holding a live admin grant.
    LastAdmin,
    /// A disabled person is issued no token (Spec 2.13).
    Disabled,
    /// The person is already in the state asked for.
    Already,
    /// No such grant.
    NoSuchGrant,
    /// No such role.
    NoSuchRole,
    /// No such agent in the register.
    NoSuchAgent,
    /// The role and the agent do not agree: `admin` server-wide and with no
    /// agent, every other role on one agent.
    Scope(String),
    /// The person already holds the role there.
    Held,
    /// The grant was revoked already.
    Revoked,
    /// A grant whose grantee is the admin themselves, granting or revoking.
    OwnGrant,
    /// A role the admin holds a grant of on some agent.
    HoldsRole,
    /// The admin role is fixed by the store.
    Fixed,
    /// A verb outside the vocabulary.
    Vocabulary(String),
    /// The server's authority cannot mint now: its config's name moved, or
    /// it was rotated on disk since the server loaded it.
    Authority(String),
    /// The agent's row holds no live credential: it was retired, and the
    /// agent is registered again rather than rotated.
    Retired,
    /// The hand-over holds as many client configs as it may.
    HandoverFull,
    /// The plane's credential is revoked already.
    PlaneRevoked,
    /// The plane asked for is not enrolled (Spec 2.12): neither revoked nor
    /// rotated until the loop's install enrolls it.
    NotEnrolled,
    /// A paired agent takes no rotation (`link::register::Paired`).
    Paired,
    /// No such declaration row.
    NoSuchDeclaration,
    /// The row saved from is not its lineage's head (Spec 2.4).
    NotHead,
    /// Another lineage holds the name (Spec 2.4).
    NameHeld(String),
    /// A save would change its lineage's name (Spec 2.4).
    NameChanged(String),
    /// No Hugging Face account is connected (Spec 2.15).
    NotConnected,
    /// Hugging Face refused the token (Spec 2.15).
    TokenRefused,
    /// The console holds no seal key (Spec 2.15).
    NoSealKey,
    /// The stored token's seal does not open under the seal key (Spec 2.15).
    SealDoesNotOpen,
    /// The pulls' queue holds as many pulls as it takes, the count here
    /// (Spec 2.15).
    QueueFull(usize),
    /// The pull named has ended, so there is nothing to cancel (Spec 2.15).
    PullNotRunning(String),
    /// An open setup holds the name, and one holds a name at a time (Spec
    /// 6.2).
    SetupNameHeld(String),
    /// An open setup whose box is not paired holds the name: the Pair step
    /// lists it with a link to its own Pair page.
    SetupNameHeldUnpaired(String),
    /// No such setup (Spec 6.2).
    NoSuchSetup,
    /// Hugging Face holds no such repository at the revision, or none the
    /// account may see (Spec 6.2).
    NoSuchModel,
    /// The repository holds no such choice at the commit (Spec 6.2).
    NoSuchChoice,
    /// No version of the app prompt of that number stands (Spec 2.16).
    NoSuchAppPrompt,
    /// The write would leave the app prompt in use as it stands (Spec 2.16).
    AppPromptUnchanged,
    /// The switch would leave Claude Code's mode as it stands (Spec 2.16).
    ModeUnchanged,
    /// The choice is offered no pick, for the reason given (Spec 6.2).
    Unpickable(String),
    /// The setup is confirmed, and a confirmed setup never changes (Spec
    /// 6.2).
    SetupConfirmed,
    /// The placement is not kept, for the reason given (Spec 6.2).
    Unplaceable(String),
    /// Confirm waits on the members named, each not read (Spec 6.2).
    Unconfirmable(String),
    /// The setup holds no adapter's pick, so there is none to drop (Spec
    /// 6.2).
    NoAdapterPicked,
    /// The setup's box is not paired, and a declaration opens once its box
    /// is (the Planner's ruling of 2026-11-24 on the review).
    SetupUnpaired,
    /// **Confirm's transfer** (Spec 6.2, step 2): the agent's admin
    /// connection is not live, so no file can be copied.
    AdminLinkDown,
    /// The agent's admin-con takes no transfer, with the word its hello
    /// gave where it gave one.
    TransferNotOffered(Option<String>),
    /// A transfer already runs for the setup (step 5).
    TransferRunning,
    /// The transfer could not be asked, for the reason given.
    TransferNotAsked(String),
    /// The transfer ended without every file on the disk and matching, for
    /// the reason given (step 4).
    TransferFailed(String),
}

/// **admin-con's word for taking no transfer, as a person reads it** (Spec
/// 8.3): the words `frames::no_transfer` names, and none for a word of no
/// kind.
pub fn no_transfer_words(word: Option<&str>) -> &'static str {
    use crate::link::frames::no_transfer;
    match word {
        Some(no_transfer::NOT_CONFIGURED) => "its config names no models directory",
        Some(no_transfer::MISSING) => "its models directory does not exist",
        Some(no_transfer::NOT_A_DIRECTORY) => "its models directory is not a directory",
        Some(no_transfer::A_LINK) => "its models directory is a link",
        Some(no_transfer::NOT_OWN) => "its models directory is not its own user's",
        _ => "it gave no reason the console knows",
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::AuthorityGone => write!(
                f,
                "the session or the admin grant that authorized this no longer stands; sign in and begin again"
            ),
            Refusal::NoSuchPerson => write!(f, "no such person"),
            Refusal::Stale => write!(
                f,
                "that row changed since the page was read; reload it and try again"
            ),
            Refusal::Name(why) => write!(f, "{why}"),
            Refusal::Taken(name) => write!(
                f,
                "a person whose name is {name} in its canonical form stands; names are one where they differ only by case, width or composition"
            ),
            Refusal::HoldsPasskey => write!(
                f,
                "a token is issued only for a person holding no passkey; a person with one recovers by another passkey or the host's reset"
            ),
            Refusal::SignsInByToken => write!(
                f,
                "this person has been issued a sign-in token, and takes an enrollment token from the host alone"
            ),
            Refusal::LastAdmin => write!(
                f,
                "this would leave no enabled person holding the admin grant"
            ),
            Refusal::Disabled => write!(
                f,
                "this person is disabled, and a disabled person is issued no token; enable them first"
            ),
            Refusal::Already => write!(f, "the person is already so"),
            Refusal::NoSuchGrant => write!(f, "no such grant"),
            Refusal::NoSuchRole => write!(f, "no such role"),
            Refusal::NoSuchAgent => write!(f, "no such agent in the register"),
            Refusal::Scope(why) => write!(f, "{why}"),
            Refusal::Held => write!(f, "that person already holds that role there"),
            Refusal::Revoked => write!(f, "that grant is revoked already"),
            Refusal::OwnGrant => write!(
                f,
                "no person grants or revokes a grant of their own; another admin, or the host's grant commands, write it"
            ),
            Refusal::HoldsRole => write!(
                f,
                "no person edits a role they hold a grant of, since widening it widens their own grant; another admin, or the host's role set, writes it"
            ),
            Refusal::Fixed => write!(
                f,
                "the admin role is fixed by the store and carries no agent verb; nothing writes it"
            ),
            Refusal::Authority(why) => write!(f, "{why}"),
            Refusal::PlaneRevoked => write!(f, "that plane's credential is revoked already"),
            Refusal::Paired => write!(f, "{}", crate::link::register::Paired),
            Refusal::NotEnrolled => write!(
                f,
                "not_enrolled: the gate plane is not enrolled; gate-con is created at the loop's install"
            ),
            Refusal::NoSuchDeclaration => write!(f, "no such declaration"),
            Refusal::NotHead => write!(
                f,
                "that version is not its lineage's latest; open the latest and save from it"
            ),
            Refusal::NameHeld(name) => write!(
                f,
                "another declaration is named {name}; no two lineages share a name"
            ),
            Refusal::NameChanged(name) => write!(
                f,
                "this lineage is named {name}, and a lineage keeps its name; a new name is a new declaration"
            ),
            Refusal::Retired => write!(
                f,
                "that agent's row holds no live credential; register the agent again rather than rotating it"
            ),
            Refusal::HandoverFull => write!(
                f,
                "too many client configs wait to be taken; take or let expire those waiting, and begin again in a few minutes"
            ),
            Refusal::Vocabulary(verb) => write!(
                f,
                "{verb} is not in the vocabulary ({})",
                crate::store::identity::VOCABULARY.join(", ")
            ),
            Refusal::NotConnected => write!(f, "no Hugging Face account is connected"),
            Refusal::TokenRefused => write!(
                f,
                "Hugging Face refused this token, so nothing was saved; check the token on Hugging Face and paste it again"
            ),
            Refusal::NoSealKey => write!(
                f,
                "the console holds no seal key, so it can keep no token; the host's `authority seal-key` writes one"
            ),
            Refusal::SealDoesNotOpen => write!(
                f,
                "the stored token does not open under the console's seal key, which was replaced or lost; connect the account again"
            ),
            Refusal::QueueFull(held) => write!(
                f,
                "{held} downloads already wait or run, the most the queue holds, so ask again once one of them ends: their progress shows under the downloads"
            ),
            Refusal::PullNotRunning(which) => write!(
                f,
                "the pull {which} has ended, so there is nothing to cancel"
            ),
            Refusal::SetupNameHeld(name) => write!(
                f,
                "an open setup holds the name {name}, and one setup holds a name at a time, so choose another name, or continue that agent from the Agents list"
            ),
            Refusal::SetupNameHeldUnpaired(name) => write!(
                f,
                "an open setup holds the name {name}, and one setup holds a name at a time; its appliance is not paired, so choose another name, or pair it on its own Pair page, listed under Begun before and not paired"
            ),
            Refusal::NoSuchSetup => write!(f, "no such setup"),
            Refusal::NoSuchModel => write!(
                f,
                "Hugging Face shows no such repository or branch. Check the owner, the name and the branch. A private repository shows only through a connected account that may see it"
            ),
            Refusal::NoSuchAppPrompt => write!(f, "no such version of the app prompt"),
            Refusal::AppPromptUnchanged => write!(
                f,
                "the app prompt in use is already this text, so nothing was saved"
            ),
            Refusal::ModeUnchanged => write!(
                f,
                "Claude Code is already in that mode, so nothing was switched"
            ),
            Refusal::NoSuchChoice => {
                write!(f, "the repository holds no such choice at that commit")
            }
            Refusal::Unpickable(why) => write!(f, "the choice is offered no pick: {why}"),
            Refusal::SetupConfirmed => write!(
                f,
                "the setup is confirmed, and a confirmed setup never changes"
            ),
            Refusal::Unplaceable(why) => write!(f, "the placement is not kept: {why}"),
            Refusal::Unconfirmable(why) => {
                write!(f, "the build waits on these: {why}. Nothing was written")
            }
            Refusal::SetupUnpaired => write!(
                f,
                "the setup's box is not paired, and its declaration opens once it is: pair it on its own Pair page, which the Workbench's Pair step lists"
            ),
            Refusal::NoAdapterPicked => write!(
                f,
                "no adapter is picked, so there is none to drop: the agent loads its base alone"
            ),
            Refusal::AdminLinkDown => write!(
                f,
                "the agent's admin link is down, so the model cannot be copied onto its models disk: press Build it again once admin-con is connected. Nothing was written"
            ),
            Refusal::TransferNotOffered(word) => write!(
                f,
                "the agent's admin-con takes no transfer: {}. Set its models directory and restart it, then press Build it again: the build copies the model only through that transfer, which finds a file already copied there by hand with `admin-con setup pull` at the appliance's console and moves no byte of it. Nothing was written",
                no_transfer_words(word.as_deref())
            ),
            Refusal::TransferRunning => write!(
                f,
                "the model is already being copied onto the agent's models disk: its progress shows on this page"
            ),
            Refusal::TransferNotAsked(why) => write!(
                f,
                "the model's copy onto the agent's models disk could not be asked: {why}. Nothing was written"
            ),
            Refusal::TransferFailed(why) => write!(
                f,
                "the model's copy onto the agent's models disk did not finish: {why}. The setup stays open: Build it again resumes the copy and skips every file already right"
            ),
        }
    }
}

/// **A person as the admin page lists them.**
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Listed {
    pub person_id: String,
    pub name: String,
    pub enabled: bool,
    pub version: i64,
    pub holds_passkey: bool,
    pub token_outstanding: bool,
    pub admin: bool,
}

/// **The authority of an admin's write**, read in its transaction under the
/// identity exclusion: the session standing and its person holding a live
/// admin grant.
pub async fn admin_stands(
    tx: &mut Transaction<'_, Postgres>,
    session_id: i64,
    admin: &str,
) -> anyhow::Result<bool> {
    if !session_stands(tx, session_id, admin).await? {
        return Ok(false);
    }
    holds_live_admin(tx, admin).await
}

async fn holds_live_admin(
    tx: &mut Transaction<'_, Postgres>,
    person: &str,
) -> anyhow::Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM role_grant \
         WHERE person_id = $1 AND role = 'admin' AND revoked_at IS NULL)",
    )
    .bind(person)
    .fetch_one(&mut **tx)
    .await?)
}

/// **The person's admin grant standing, their session not read**: a live
/// admin grant held by an enabled person. Confirm's tuple write after its
/// transfer checks this alone (Spec 6.2, this document's election of
/// 2026-11-29), since the post that asked the transfer checked the session
/// and a copy of 58.6 GB can outlast an idle hour.
pub(crate) async fn grant_authorized(
    tx: &mut Transaction<'_, Postgres>,
    person: &str,
) -> anyhow::Result<Result<(), Refusal>> {
    let stands: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM role_grant g JOIN person p ON p.person_id = g.person_id \
         WHERE g.person_id = $1 AND g.role = 'admin' AND g.revoked_at IS NULL AND p.enabled)",
    )
    .bind(person)
    .fetch_one(&mut **tx)
    .await?;
    Ok(if stands {
        Ok(())
    } else {
        Err(Refusal::AuthorityGone)
    })
}

/// The authority checked, or the write refused as its authority gone.
pub(crate) async fn authorized(
    tx: &mut Transaction<'_, Postgres>,
    session_id: i64,
    admin: &str,
) -> anyhow::Result<Result<(), Refusal>> {
    let stands = admin_stands(tx, session_id, admin).await?;
    Ok(if stands {
        Ok(())
    } else {
        Err(Refusal::AuthorityGone)
    })
}

impl Store {
    /// **Whether a person holds a live admin grant and is enabled**, for the
    /// page's gate. A write re-checks it in its own transaction.
    pub async fn is_admin(&self, person: &str) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM role_grant g JOIN person p ON p.person_id = g.person_id \
             WHERE g.person_id = $1 AND g.role = 'admin' AND g.revoked_at IS NULL AND p.enabled)",
        )
        .bind(person)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **Every person, as the admin page lists them**: enabled or not,
    /// whether they hold a passkey, whether a token is outstanding, whether
    /// they hold the admin grant. Nothing of an agent.
    pub async fn listed_persons(&self) -> anyhow::Result<Vec<Listed>> {
        Ok(sqlx::query_as(
            "SELECT p.person_id, p.name, p.enabled, p.version, \
             EXISTS (SELECT 1 FROM passkey k WHERE k.person_id = p.person_id) AS holds_passkey, \
             EXISTS (SELECT 1 FROM enrollment_token t WHERE t.person_id = p.person_id \
               AND t.ended_at IS NULL AND t.expires_at > now()) AS token_outstanding, \
             EXISTS (SELECT 1 FROM role_grant g WHERE g.person_id = p.person_id \
               AND g.role = 'admin' AND g.revoked_at IS NULL) AS admin \
             FROM person p ORDER BY p.name_key",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// **A person enrolled by an admin**: the row, its canonical name unique
    /// and never an identity's shape, and a token issued for it, answered
    /// once.
    pub async fn admin_enroll(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        person_id: &str,
        name: &str,
        hours: u32,
    ) -> anyhow::Result<Result<IssuedToken, Refusal>> {
        let name = match identity::given_name(name) {
            Ok(name) => name,
            Err(why) => return Ok(Err(Refusal::Name(why))),
        };
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        if identity::name_taken(&mut tx, &identity::name_key(&name)).await? {
            return Ok(Err(Refusal::Taken(name)));
        }
        identity::insert_person(&mut tx, person_id, &name, Some(admin)).await?;
        let token = identity::issue_token(&mut tx, person_id, hours, Supersedes::Issue).await?;
        commit_with_outcome(tx, "person enroll", self, first).await?;
        Ok(Ok(token))
    }

    /// **A token issued by an admin** for a person holding no passkey, an
    /// earlier live token superseded: the token and the person's name.
    pub async fn admin_issue_token(
        &self,
        session: &Session,
        first: &str,
        person: &str,
        hours: u32,
    ) -> anyhow::Result<Result<(IssuedToken, String), Refusal>> {
        let (session_id, admin) = (session.session_id, session.person_id.as_str());
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        let name: Option<String> =
            sqlx::query_scalar("SELECT name FROM person WHERE person_id = $1")
                .bind(person)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(name) = name else {
            return Ok(Err(Refusal::NoSuchPerson));
        };
        if enabled(&mut tx, person).await? != Some(true) {
            return Ok(Err(Refusal::Disabled));
        }
        if identity::holds_passkey(&mut tx, person).await? {
            return Ok(Err(Refusal::HoldsPasskey));
        }
        // **A person who signs in by token may hold no passkey and still hold
        // access** (Spec 2.13): an admin's token would let the admin enroll
        // their own authenticator onto them, so the host alone issues one.
        if identity::ever_issued_sign_in_token(&mut tx, person).await? {
            return Ok(Err(Refusal::SignsInByToken));
        }
        // **Never over a later one** (Spec 2.13, #161): a write that stalled
        // does not supersede a token issued, or bring back one ended, since
        // the admin asked.
        let moved: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM enrollment_token WHERE person_id = $1 \
             AND (issued_at > $2 OR ended_at > $2))",
        )
        .bind(person)
        .bind(session.read_at)
        .fetch_one(&mut *tx)
        .await?;
        if moved {
            return Ok(Err(Refusal::Stale));
        }
        let token = identity::issue_token(&mut tx, person, hours, Supersedes::Issue).await?;
        commit_with_outcome(tx, "person token", self, first).await?;
        Ok(Ok((token, name)))
    }

    /// **A person disabled by an admin**, at the version the page read:
    /// their outstanding tokens revoked in the same write, refused where it
    /// would leave no enabled person holding a live admin grant. **Their open
    /// sessions end in the same write** (Spec 2.8), so none serves again
    /// after an enable.
    pub async fn admin_disable(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        person: &str,
        version: i64,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        let Some(enabled) = enabled(&mut tx, person).await? else {
            return Ok(Err(Refusal::NoSuchPerson));
        };
        if !enabled {
            return Ok(Err(Refusal::Already));
        }
        if holds_live_admin(&mut tx, person).await? && admins_besides(&mut tx, person).await? == 0 {
            return Ok(Err(Refusal::LastAdmin));
        }
        #[cfg(test)]
        hold_inside(admin).await;
        if !set_enabled(&mut tx, person, version, false, admin).await? {
            return Ok(Err(Refusal::Stale));
        }
        revoke_tokens(&mut tx, person).await?;
        identity::end_sessions(&mut tx, person).await?;
        commit_with_outcome(tx, "person disable", self, first).await?;
        Ok(Ok(()))
    }

    /// **A disabled person enabled again by an admin**, at the version the
    /// page read.
    pub async fn admin_enable(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        person: &str,
        version: i64,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        let Some(enabled) = enabled(&mut tx, person).await? else {
            return Ok(Err(Refusal::NoSuchPerson));
        };
        if enabled {
            return Ok(Err(Refusal::Already));
        }
        if !set_enabled(&mut tx, person, version, true, admin).await? {
            return Ok(Err(Refusal::Stale));
        }
        // **And with no token** (Spec 2.13): one that stands was issued while
        // the person was disabled, and the enable makes it usable to nobody.
        revoke_tokens(&mut tx, person).await?;
        // **A person enabled begins with no session** (Spec 2.8): one whose
        // disable was written before it closed any may hold an open row.
        identity::end_sessions(&mut tx, person).await?;
        commit_with_outcome(tx, "person enable", self, first).await?;
        Ok(Ok(()))
    }

    /// **A person renamed by an admin**, at the version the page read: the
    /// name never an identity's shape, and unique in its canonical form
    /// among every other person.
    pub async fn admin_rename(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        person: &str,
        version: i64,
        name: &str,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let name = match identity::given_name(name) {
            Ok(name) => name,
            Err(why) => return Ok(Err(Refusal::Name(why))),
        };
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = authorized(&mut tx, session_id, admin).await? {
            return Ok(Err(refusal));
        }
        if enabled(&mut tx, person).await?.is_none() {
            return Ok(Err(Refusal::NoSuchPerson));
        }
        let key = identity::name_key(&name);
        let held_by_another: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM person WHERE name_key = $1 AND person_id <> $2)",
        )
        .bind(&key)
        .bind(person)
        .fetch_one(&mut *tx)
        .await?;
        if held_by_another {
            return Ok(Err(Refusal::Taken(name)));
        }
        let moved = sqlx::query(
            "UPDATE person SET name = $3, name_key = $4, author = $5, version = version + 1 \
             WHERE person_id = $1 AND version = $2",
        )
        .bind(person)
        .bind(version)
        .bind(&name)
        .bind(&key)
        .bind(admin)
        .execute(&mut *tx)
        .await?;
        if moved.rows_affected() != 1 {
            return Ok(Err(Refusal::Stale));
        }
        commit_with_outcome(tx, "person rename", self, first).await?;
        Ok(Ok(()))
    }
}

async fn enabled(tx: &mut Transaction<'_, Postgres>, person: &str) -> anyhow::Result<Option<bool>> {
    Ok(
        sqlx::query_scalar("SELECT enabled FROM person WHERE person_id = $1")
            .bind(person)
            .fetch_optional(&mut **tx)
            .await?,
    )
}

/// The enabled persons other than `person` holding a live admin grant.
async fn admins_besides(tx: &mut Transaction<'_, Postgres>, person: &str) -> anyhow::Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(DISTINCT g.person_id) FROM role_grant g JOIN person p ON p.person_id = g.person_id \
         WHERE g.role = 'admin' AND g.revoked_at IS NULL AND p.enabled AND g.person_id <> $1",
    )
    .bind(person)
    .fetch_one(&mut **tx)
    .await?)
}

/// **Every token of the person's that stands is revoked**, the one that
/// enrolls a passkey and the one that signs in (Spec 2.13), at a disable and
/// at an enable, so neither crosses from one state to the other.
async fn revoke_tokens(tx: &mut Transaction<'_, Postgres>, person: &str) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE enrollment_token SET ended_at = clock_timestamp(), ended = 'revoked' \
         WHERE person_id = $1 AND ended_at IS NULL",
    )
    .bind(person)
    .execute(&mut **tx)
    .await?;
    identity::end_sign_in_token(tx, person, "revoked").await
}

/// The person's state set at the version read, authored by the admin.
/// Whether the row moved.
async fn set_enabled(
    tx: &mut Transaction<'_, Postgres>,
    person: &str,
    version: i64,
    enabled: bool,
    admin: &str,
) -> anyhow::Result<bool> {
    let moved = sqlx::query(
        "UPDATE person SET enabled = $3, author = $4, version = version + 1 \
         WHERE person_id = $1 AND version = $2",
    )
    .bind(person)
    .bind(version)
    .bind(enabled)
    .bind(admin)
    .execute(&mut **tx)
    .await?;
    Ok(moved.rows_affected() == 1)
}

/// A hold inside an admin's disable or revocation, after its authority and
/// its last-admin count are read and before it writes, keyed by the admin,
/// one of a list so tests running at once each keep their own: where the
/// exclusion did not serialize two such writes, both counts would read the
/// other admin live.
#[cfg(test)]
pub(crate) type AdminHold = (
    String,
    std::sync::Arc<tokio::sync::Notify>,
    std::sync::Arc<tokio::sync::Notify>,
);

#[cfg(test)]
pub(crate) static INSIDE_HOLD: std::sync::Mutex<Vec<AdminHold>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
pub(crate) async fn hold_inside(admin: &str) {
    let hold = {
        let mut holds = INSIDE_HOLD.lock().unwrap();
        holds
            .iter()
            .position(|(key, ..)| key == admin)
            .map(|at| holds.remove(at))
    };
    if let Some((_, read, release)) = hold {
        read.notify_one();
        release.notified().await;
    }
}
