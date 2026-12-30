//! conforms: web-every-verb-asked-is-audited
//!
//! **The audit's one writer** (Spec 2.13, `docs/project/design-2026-10-07-iam.md`
//! section 10). Nothing else in the crate inserts into `audit`, which a test
//! holds by reading the tree, so "every act is audited" is checkable by
//! reading one call graph: each audited act sits between the first record
//! this module writes and the outcome record naming it.
//!
//! **Two records per act and never a rewrite**: a first record before the
//! act, which answers its identity; the outcome naming it once the act has
//! answered; a refusal at the first gate as one record carrying its refusal.
//! The table refuses every update, delete and truncate (migration `0014`).
//!
//! **A record holds no secret.** The outcome is `ok` or `failed` and never
//! the act's error text, which can carry a path; a refusal's text is the
//! caller's, and names no credential.

#[cfg(test)]
use crate::deadline::hold::{self, Point};
use crate::store::Store;
use crate::store::commit::OUTCOME_LOCK_CLASS;

/// **Who acted, and how it was authenticated.** The host, a person and the
/// server are the principals this crate writes as.
#[derive(Debug, Clone, Copy)]
pub enum Principal<'a> {
    /// A command on the server's host, carrying the name it was given with
    /// `--author` as an unverified claim.
    Host { author: Option<&'a str> },
    /// **The server, for its own asks** (Spec 2.13, design section 10): the
    /// `show` it asks at an admission and at each opening of the trace
    /// door, its method `server`, as the schema pairs them.
    Server,
    /// A person, by their identity, and how they were authenticated.
    Person {
        person_id: &'a str,
        method: PersonMethod,
    },
    /// **A person, by an ask through the hooks' door** (Spec 2.17): the
    /// person the peer's uid maps to, by the method `hooks`, with Claude
    /// Code's session identifier kept beside them as an unverified claim.
    Hooks {
        person_id: &'a str,
        session: &'a str,
    },
    /// **A person's program, by its key** (Spec 2.18): its owner is the
    /// record's person, and the program stands beside, so what a program
    /// did is never read as what its owner typed.
    Program { owner: &'a str, program: &'a str },
}

/// **What a record holds beside its person**, and in which column: a hooks
/// ask's claimed session, or the program that asked.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Beside<T> {
    None,
    Session(T),
    Program(T),
}

impl<T> Beside<T> {
    /// The statement for what stands beside, of the three.
    fn statement(&self, of: &Statements) -> &'static str {
        match self {
            Beside::None => of.plain,
            Beside::Session(_) => of.session,
            Beside::Program(_) => of.program,
        }
    }

    fn value(&self) -> Option<&T> {
        match self {
            Beside::None => None,
            Beside::Session(v) | Beside::Program(v) => Some(v),
        }
    }
}

/// One record's statement in its three forms. **The plain one names neither
/// column**, so a store that an older migration left is written as before.
struct Statements {
    plain: &'static str,
    session: &'static str,
    program: &'static str,
}

/// **How a person was authenticated** for the act (Spec 2.13): the methods
/// the audit's schema admits, as this crate comes to write them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonMethod {
    /// An enrollment token, which authenticates its person for the one
    /// write it is redeemed for and nothing else.
    EnrollmentToken,
    /// A passkey assertion the library verified: a sign-in, the fresh
    /// assertion before a passkey's addition and the addition it
    /// authorizes, and an assertion whose counter the rule refused, the
    /// signature having proved its person.
    PasskeyAssertion,
    /// A live session: what a signed-in person does with it, removing one
    /// of their passkeys among them.
    Session,
    /// **A sign-in token the host issued** (Spec 2.13, the operator's ruling
    /// of 2026-11-10), which authenticates its person for the session's
    /// opening it is redeemed for and nothing else.
    SignInToken,
}

impl Principal<'_> {
    fn kind(&self) -> &'static str {
        match self {
            Principal::Host { .. } => "host",
            Principal::Server => "server",
            Principal::Person { .. } | Principal::Hooks { .. } => "person",
            Principal::Program { .. } => "program",
        }
    }

    fn method(&self) -> &'static str {
        match self {
            Principal::Host { .. } => "host",
            Principal::Server => "server",
            Principal::Person {
                method: PersonMethod::EnrollmentToken,
                ..
            } => "enrollment token",
            Principal::Person {
                method: PersonMethod::PasskeyAssertion,
                ..
            } => "passkey assertion",
            Principal::Person {
                method: PersonMethod::Session,
                ..
            } => "session",
            Principal::Person {
                method: PersonMethod::SignInToken,
                ..
            } => "sign-in token",
            Principal::Hooks { .. } => "hooks",
            Principal::Program { .. } => "program key",
        }
    }

    fn claimed_author(&self) -> Option<&str> {
        match self {
            Principal::Host { author } => *author,
            Principal::Server
            | Principal::Person { .. }
            | Principal::Hooks { .. }
            | Principal::Program { .. } => None,
        }
    }

    /// What stands beside the record's person.
    fn beside(&self) -> Beside<&str> {
        match self {
            Principal::Hooks { session, .. } => Beside::Session(session),
            Principal::Program { program, .. } => Beside::Program(program),
            _ => Beside::None,
        }
    }

    fn person_id(&self) -> Option<&str> {
        match self {
            Principal::Host { .. } | Principal::Server => None,
            Principal::Person { person_id, .. } | Principal::Hooks { person_id, .. } => {
                Some(person_id)
            }
            Principal::Program { owner, .. } => Some(owner),
        }
    }
}

/// **What was acted on**, by kind and identity (Spec 2.13): the server's
/// authority, which has no identity of its own, an agent's row, a person, a
/// grant, or a role by its name.
#[derive(Debug, Clone, Copy)]
pub enum Target<'a> {
    Authority,
    Agent(&'a str),
    Person(&'a str),
    Grant(&'a str),
    Role(&'a str),
    /// A passkey, by its own identity (`pk-`).
    Passkey(&'a str),
    /// An alert, by its own identity (`al-`), for its acknowledgement.
    Alert(&'a str),
    /// A declaration's row, by its own identity (`de-`), for its save.
    Declaration(&'a str),
    /// The Hugging Face account, the console's one setting of its kind,
    /// naming no row as the authority does (Spec 2.15).
    HuggingFace,
    /// A model pull, by its own identity (`mp-`), for its ask (Spec 2.15).
    ModelPull(&'a str),
    /// An agent's setup, by its own identity (`st-`), for every write of
    /// the setup pages (Spec 6.2).
    Setup(&'a str),
    /// An operator's SSH public key, by its own identity (`sk-`), for its
    /// add and its removal (Spec 6.2).
    SshKey(&'a str),
    /// An ask to Claude Code's services, by its own identity (`ca-`), its
    /// details in its `claude_ask` row (Spec 2.16, migration `0040`).
    Ask(&'a str),
    /// A version of an agent's loop, by its own identity (`lp-`), for its
    /// save (Spec 6.3).
    Loop(&'a str),
    /// A version of an agent's loop object, by its own identity (`ob-`),
    /// for its save (Spec 6.3, migration `0046`).
    Object(&'a str),
    /// A version of a drawn card, by its own identity (`dr-`), for its
    /// save (Spec 6.3, migration `0049`).
    Sketch(&'a str),
    /// A move on the Loop page's board, by its row's own identity (`bp-`),
    /// for the move (Spec 6.3, migration `0050`).
    Place(&'a str),
    /// A wire of the loop's drawing, by its row's own identity (`bw-`),
    /// for its addition (Spec 6.3, migration `0059`).
    Wire(&'a str),
    /// A removal or restore on the loop's drawing, by its row's own
    /// identity (`br-`) (Spec 6.3, migration `0060`).
    Removal(&'a str),
    /// An undo on the loop's drawing, by its row's own identity (`bu-`)
    /// (Spec 6.3, migration `0060`).
    Undo(&'a str),
    /// A turn of an agent's conversation with Claude Code, by its own
    /// identity (`ct-`), for the server's follow of it (Spec 2.16,
    /// migration `0052`).
    Turn(&'a str),
    /// The app prompt, the console's one text of its kind, naming no row
    /// as the Hugging Face account does (Spec 2.16, migration `0053`).
    AppPrompt,
    /// Claude Code's mode switch, naming no row (Spec 2.16, migration
    /// `0054`).
    ClaudeMode,
    /// A saved version of an agent's system prompt, by its row's own
    /// identity (`sp-`), for its save (Spec 6.3, migration `0064`).
    SystemPrompt(&'a str),
    /// A version of a declared state entry, by the entry's identity
    /// (`se-`), for its declaring, revising and retiring (Spec 6.4,
    /// migration `0068`).
    StateEntry(&'a str),
    /// A drafted value of a state entry, by its row's identity (`sd-`), for
    /// its save (Spec 6.4, migration `0068`).
    StateDraft(&'a str),
    /// A change Claude Code made over a value it did not read, by its
    /// identity (`sh-`), for a person's confirm or discard of it (Spec
    /// 6.4, migration `0068`).
    StateHeld(&'a str),
    /// A schema template, by its identity (`sc-`), for its making (Spec
    /// 6.4, migration `0072`).
    Schema(&'a str),
    /// A template's version, by its identity (`sv-`), for its save (Spec
    /// 6.4, migration `0072`).
    SchemaVersion(&'a str),
    /// A row of a staged table, by its identity (`sr-`), for a person's
    /// edit or removal of it (Spec 6.4, migration `0072`).
    StateRow(&'a str),
    /// A CSV import of a table's rows, by its identity (`si-`), one record
    /// for all its rows (Spec 6.4, migration `0072`).
    StateImport(&'a str),
    /// A program that talks to an agent, by its identity (`pg-`), for its
    /// making, its new key, its day's count and its end (Spec 2.18,
    /// migration `0094`).
    Program(&'a str),
}

impl Target<'_> {
    fn kind(&self) -> &'static str {
        match self {
            Target::Authority => "authority",
            Target::Agent(_) => "agent",
            Target::Person(_) => "person",
            Target::Grant(_) => "grant",
            Target::Role(_) => "role",
            Target::Passkey(_) => "passkey",
            Target::Alert(_) => "alert",
            Target::Declaration(_) => "declaration",
            Target::HuggingFace => "hugging_face",
            Target::ModelPull(_) => "model_pull",
            Target::Setup(_) => "setup",
            Target::SshKey(_) => "ssh_key",
            Target::Ask(_) => "ask",
            Target::Loop(_) => "loop",
            Target::Object(_) => "object",
            Target::Sketch(_) => "sketch",
            Target::Place(_) => "place",
            Target::Wire(_) => "wire",
            Target::Removal(_) => "removal",
            Target::Undo(_) => "undo",
            Target::Turn(_) => "turn",
            Target::AppPrompt => "app_prompt",
            Target::ClaudeMode => "claude_mode",
            Target::SystemPrompt(_) => "system_prompt",
            Target::StateEntry(_) => "state_entry",
            Target::StateDraft(_) => "state_draft",
            Target::StateHeld(_) => "state_held",
            Target::Schema(_) => "schema",
            Target::SchemaVersion(_) => "schema_version",
            Target::StateRow(_) => "state_row",
            Target::StateImport(_) => "state_import",
            Target::Program(_) => "program",
        }
    }

    fn id(&self) -> Option<&str> {
        match self {
            Target::Authority | Target::HuggingFace | Target::AppPrompt | Target::ClaudeMode => {
                None
            }
            Target::Agent(id)
            | Target::Person(id)
            | Target::Grant(id)
            | Target::Role(id)
            | Target::Passkey(id)
            | Target::Alert(id)
            | Target::Declaration(id)
            | Target::ModelPull(id)
            | Target::Setup(id)
            | Target::SshKey(id)
            | Target::Ask(id)
            | Target::Loop(id)
            | Target::Object(id)
            | Target::Sketch(id)
            | Target::Place(id)
            | Target::Wire(id)
            | Target::Removal(id)
            | Target::Undo(id)
            | Target::SystemPrompt(id)
            | Target::StateEntry(id)
            | Target::StateDraft(id)
            | Target::StateHeld(id)
            | Target::Schema(id)
            | Target::SchemaVersion(id)
            | Target::StateRow(id)
            | Target::StateImport(id)
            | Target::Program(id)
            | Target::Turn(id) => Some(id),
        }
    }
}

// A test's lever on the first record: the next first record on this thread
// fails as a store refusing the insert would, so a test can show an act
// never lands without its record.
#[cfg(test)]
thread_local! {
    pub(crate) static FAIL_FIRST_RECORD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The same lever on a refusal's record.
    pub(crate) static FAIL_REFUSAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A test's lever on the next first record written under its own
    /// identity (`audit_first_as`): what its insert does around its commit.
    pub(crate) static FIRST_FAULT: std::cell::Cell<Option<FirstFault>> = const { std::cell::Cell::new(None) };
}

/// What a test makes the next `audit_first_as` do around its commit.
#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub(crate) enum FirstFault {
    /// Commit, then hold the answer this long.
    DelayAnswer(std::time::Duration),
    /// Commit, then lose the answer.
    LoseAnswer,
    /// Lose the answer before the commit, which lands this much later: a
    /// connection that failed while its backend still completed the COMMIT.
    CommitLate(std::time::Duration),
    /// Never commit.
    Abort,
}

/// **A first record's identity, drawn on the server** (Spec 2.13): the
/// audit's own shape, `au-` and sixteen hex digits from the operating
/// system's random source, so the step that writes it owns its answer from
/// before its insert.
pub fn draw_audit_id() -> String {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).expect("the operating system's random source answers");
    format!("au-{}", crate::store::identity::hex(&bytes))
}

/// **A first record's members, owned**, so its write can run in a task of
/// its own that its asker cannot cancel.
#[derive(Debug, Clone)]
pub struct FirstRecord {
    principal: &'static str,
    person_id: Option<String>,
    method: &'static str,
    claimed_author: Option<String>,
    beside: Beside<String>,
    target_kind: &'static str,
    target_id: Option<String>,
    action: String,
}

impl FirstRecord {
    pub fn new(principal: Principal<'_>, target: Target<'_>, action: &str) -> Self {
        Self {
            principal: principal.kind(),
            person_id: principal.person_id().map(str::to_owned),
            method: principal.method(),
            claimed_author: principal.claimed_author().map(str::to_owned),
            beside: match principal.beside() {
                Beside::None => Beside::None,
                Beside::Session(session) => Beside::Session(session.to_owned()),
                Beside::Program(program) => Beside::Program(program.to_owned()),
            },
            target_kind: target.kind(),
            target_id: target.id().map(str::to_owned),
            action: action.to_owned(),
        }
    }
}

/// **Which act's save point an `ok` outcome keeps** (Spec 7.9, 7.12): the
/// tables' install, the state's install or the state's seed, each whose
/// answer at exit 0 the door has checked names one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavePointOf {
    Tables,
    StateInstall,
    StateSeed,
}

impl SavePointOf {
    /// The statement that keeps the save point beside its first record.
    fn insert(self) -> &'static str {
        match self {
            SavePointOf::Tables => {
                "INSERT INTO tables_install_answer (first_record, save_point) VALUES ($1, $2)"
            }
            SavePointOf::StateInstall => {
                "INSERT INTO state_install_answer (first_record, save_point) VALUES ($1, $2)"
            }
            SavePointOf::StateSeed => {
                "INSERT INTO state_seed_answer (first_record, save_point) VALUES ($1, $2)"
            }
        }
    }

    /// The statement that reads the save point kept beside a first record.
    fn select(self) -> &'static str {
        match self {
            SavePointOf::Tables => {
                "SELECT save_point FROM tables_install_answer WHERE first_record = $1"
            }
            SavePointOf::StateInstall => {
                "SELECT save_point FROM state_install_answer WHERE first_record = $1"
            }
            SavePointOf::StateSeed => {
                "SELECT save_point FROM state_seed_answer WHERE first_record = $1"
            }
        }
    }
}

/// The outcome record's one statement: its principal, target and action
/// copied from the first it answers.
const OUTCOME: &str = "INSERT INTO audit (principal, person_id, method, claimed_author, \
     target_kind, target_id, action, answers, outcome) \
     SELECT principal, person_id, method, claimed_author, target_kind, target_id, \
     action, audit_id, $2 FROM audit WHERE audit_id = $1 AND answers IS NULL \
     AND refusal IS NULL RETURNING audit_id";

/// **A refusal's statements**, its record and the refusal together: the
/// plain one, a hooks ask's with its session's claim (migration `0083`), and
/// a program's with the program (migration `0094`). An outcome carries
/// neither of its own: it answers its first, which holds it.
const REFUSAL: Statements = Statements {
    plain: "INSERT INTO audit (principal, person_id, method, claimed_author, target_kind, \
        target_id, action, refusal) VALUES ($1, $8, $2, $3, $4, $5, $6, $7) RETURNING audit_id",
    session: "INSERT INTO audit (principal, person_id, method, claimed_author, \
        target_kind, target_id, action, refusal, claimed_session) \
        VALUES ($1, $8, $2, $3, $4, $5, $6, $7, $9) RETURNING audit_id",
    program: "INSERT INTO audit (principal, person_id, method, claimed_author, \
        target_kind, target_id, action, refusal, program_id) \
        VALUES ($1, $8, $2, $3, $4, $5, $6, $7, $9) RETURNING audit_id",
};

/// A first record's statements, in the same three forms.
const FIRST: Statements = Statements {
    plain: "INSERT INTO audit (principal, person_id, method, claimed_author, target_kind, \
        target_id, action) VALUES ($1, $7, $2, $3, $4, $5, $6) RETURNING audit_id",
    session: "INSERT INTO audit (principal, person_id, method, claimed_author, \
        target_kind, target_id, action, claimed_session) \
        VALUES ($1, $7, $2, $3, $4, $5, $6, $8) RETURNING audit_id",
    program: "INSERT INTO audit (principal, person_id, method, claimed_author, \
        target_kind, target_id, action, program_id) \
        VALUES ($1, $7, $2, $3, $4, $5, $6, $8) RETURNING audit_id",
};

/// A first record's statements under an identity its writer drew.
const FIRST_AS: Statements = Statements {
    plain: "INSERT INTO audit (audit_id, principal, person_id, method, claimed_author, \
        target_kind, target_id, action) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    session: "INSERT INTO audit (audit_id, principal, person_id, method, claimed_author, \
        target_kind, target_id, action, claimed_session) \
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    program: "INSERT INTO audit (audit_id, principal, person_id, method, claimed_author, \
        target_kind, target_id, action, program_id) \
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
};

impl Store {
    /// **The first record, written before the act**, answering its
    /// identity. An act whose first record cannot be written does not act:
    /// the caller answers this error instead.
    pub async fn audit_first(
        &self,
        principal: Principal<'_>,
        target: Target<'_>,
        action: &str,
    ) -> anyhow::Result<String> {
        #[cfg(test)]
        if FAIL_FIRST_RECORD.with(|f| f.replace(false)) {
            anyhow::bail!("a test fault refused the first record");
        }
        let beside = principal.beside();
        let mut first = sqlx::query_scalar::<_, String>(beside.statement(&FIRST))
            .bind(principal.kind())
            .bind(principal.method())
            .bind(principal.claimed_author())
            .bind(target.kind())
            .bind(target.id())
            .bind(action)
            .bind(principal.person_id());
        if let Some(beside) = beside.value() {
            first = first.bind(*beside);
        }
        let id: String = first.fetch_one(&self.pool).await?;
        Ok(id)
    }

    /// **The first record, inside the act's own transaction**: for an act
    /// that another act's write carries, so the act, its first record and
    /// the outcome [`Store::audit_outcome_in`] writes after it commit
    /// together or not at all. A write that rolls back leaves no record of
    /// an act that never stood.
    pub async fn audit_first_in(
        conn: &mut sqlx::PgConnection,
        principal: Principal<'_>,
        target: Target<'_>,
        action: &str,
    ) -> anyhow::Result<String> {
        let beside = principal.beside();
        let mut first = sqlx::query_scalar::<_, String>(beside.statement(&FIRST))
            .bind(principal.kind())
            .bind(principal.method())
            .bind(principal.claimed_author())
            .bind(target.kind())
            .bind(target.id())
            .bind(action)
            .bind(principal.person_id());
        if let Some(beside) = beside.value() {
            first = first.bind(*beside);
        }
        let id: String = first.fetch_one(&mut *conn).await?;
        Ok(id)
    }

    /// **A first record under the identity its writer drew, in a transaction
    /// that first takes the record's outcome lock** (`store::commit`'s
    /// class, the identity's `hashtext`), held until the transaction ends.
    /// `audit_unsent` takes the same lock, so a `failed` outcome written for
    /// a first whose answer was lost waits for this transaction to commit or
    /// abort, and then lands exactly where the first did.
    pub async fn audit_first_as(&self, id: &str, record: &FirstRecord) -> anyhow::Result<()> {
        #[cfg(test)]
        if FAIL_FIRST_RECORD.with(|f| f.replace(false)) {
            anyhow::bail!("a test fault refused the first record");
        }
        #[cfg(test)]
        let fault = FIRST_FAULT.with(|f| f.take());
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock($1, hashtext($2))")
            .bind(OUTCOME_LOCK_CLASS)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let mut first = sqlx::query(record.beside.statement(&FIRST_AS))
            .bind(id)
            .bind(record.principal)
            .bind(&record.person_id)
            .bind(record.method)
            .bind(&record.claimed_author)
            .bind(record.target_kind)
            .bind(&record.target_id)
            .bind(&record.action);
        if let Some(beside) = record.beside.value() {
            first = first.bind(beside);
        }
        first.execute(&mut *tx).await?;
        #[cfg(test)]
        match fault {
            Some(FirstFault::Abort) => anyhow::bail!("a test fault aborted the first record"),
            Some(FirstFault::CommitLate(after)) => {
                tokio::spawn(async move {
                    tokio::time::sleep(after).await;
                    let _ = tx.commit().await;
                });
                anyhow::bail!("a test fault lost the first record's answer before its commit");
            }
            _ => {}
        }
        #[cfg(test)]
        hold::commit(Point::FirstRecord).await;
        tx.commit().await?;
        #[cfg(test)]
        match fault {
            Some(FirstFault::DelayAnswer(after)) => tokio::time::sleep(after).await,
            Some(FirstFault::LoseAnswer) => {
                anyhow::bail!("a test fault lost the first record's answer after its commit")
            }
            _ => {}
        }
        Ok(())
    }

    /// **The `failed` outcome of a first whose frame never left**, once the
    /// first's own transaction has ended: the record's outcome lock taken
    /// first, as `audit_first_as` took it, then the outcome's one statement,
    /// which lands only where the first did. Answers whether it landed; a
    /// first that never committed gets nothing.
    pub async fn audit_unsent(&self, first: &str) -> anyhow::Result<bool> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock($1, hashtext($2))")
            .bind(OUTCOME_LOCK_CLASS)
            .bind(first)
            .execute(&mut *tx)
            .await?;
        let landed: Option<String> = sqlx::query_scalar(OUTCOME)
            .bind(first)
            .bind("failed")
            .fetch_optional(&mut *tx)
            .await?;
        #[cfg(test)]
        hold::commit(Point::Unsent).await;
        tx.commit().await?;
        Ok(landed.is_some())
    }

    /// **The outcome record, naming the first**: its principal, target and
    /// action copied from the first in the one statement, so the two never
    /// disagree, and the outcome `ok` or `failed`.
    pub async fn audit_outcome(&self, first: &str, ok: bool) -> anyhow::Result<String> {
        let outcome = sqlx::query_scalar::<_, String>(OUTCOME)
            .bind(first)
            .bind(if ok { "ok" } else { "failed" });
        #[cfg(test)]
        if let Some(mut conn) = hold::statement(Point::Outcome, &self.pool, OUTCOME).await? {
            return outcome
                .fetch_optional(&mut *conn)
                .await?
                .ok_or_else(|| anyhow::anyhow!("{first} is not a first record"));
        }
        let id: String = outcome
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| anyhow::anyhow!("{first} is not a first record"))?;
        Ok(id)
    }

    /// **The `ok` outcome and the save point its answer published, in one
    /// transaction** (Spec 7.9, 7.12): written by the connection that took
    /// the answer, so an install's `ok` never stands without its save point
    /// beside it, whatever became of the ask's waiter. Where the save point
    /// cannot be kept, neither is the outcome.
    pub async fn audit_outcome_keeping(
        &self,
        first: &str,
        of: SavePointOf,
        save_point: &str,
    ) -> anyhow::Result<String> {
        let mut tx = self.pool.begin().await?;
        let id = Self::audit_outcome_in(&mut tx, first).await?;
        sqlx::query(of.insert())
            .bind(first)
            .bind(save_point)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// **A loop's install or removal's outcome, and the end of the request
    /// it was asked from, in one transaction** (Spec 2.17; migration
    /// `0086`): written by the connection that took admin's answer, so a try
    /// from a request recorded `ok` ends that request `installed` or
    /// `removed` whatever became of the page that asked it, a 202 among
    /// them. An outcome not `ok`, a try that names no request, and a request
    /// ended already (replaced, dismissed, withdrawn or dropped while the try
    /// ran on) end nothing. Where the end cannot be written, neither is the
    /// outcome, and the write is tried again as any outcome's.
    pub async fn audit_outcome_ending(&self, first: &str, ok: bool) -> anyhow::Result<String> {
        if !ok {
            return self.audit_outcome(first, false).await;
        }
        let mut tx = self.pool.begin().await?;
        let id = Self::audit_outcome_in(&mut tx, first).await?;
        sqlx::query(
            "UPDATE loop_request SET \
               ended = CASE kind WHEN 'install' THEN 'installed' ELSE 'removed' END, \
               ended_at = clock_timestamp(), ended_by = $1 \
             WHERE ended IS NULL AND request_id IN ( \
               SELECT request_id FROM loop_install WHERE first_record = $1 \
               UNION ALL SELECT request_id FROM laid_loop_removal WHERE first_record = $1)",
        )
        .bind(first)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// **The save point kept beside an install's or a seed's record**, none
    /// where its answer's was not kept.
    pub async fn save_point_kept(
        &self,
        of: SavePointOf,
        first: &str,
    ) -> anyhow::Result<Option<String>> {
        Ok(sqlx::query_scalar(of.select())
            .bind(first)
            .fetch_optional(&self.pool)
            .await?)
    }

    /// **Whether a first record's outcome has landed**: the read a write
    /// tried again makes after a failure, since the one-outcome index
    /// refuses a second outcome where the first try committed and its
    /// answer was lost.
    pub async fn audit_outcome_landed(&self, first: &str) -> anyhow::Result<bool> {
        Ok(
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM audit WHERE answers = $1)")
                .bind(first)
                .fetch_one(&self.pool)
                .await?,
        )
    }

    /// **The `ok` outcome, inside the act's own transaction** (Spec 2.13):
    /// written on the act's connection before its commit, so the effect and
    /// the outcome answering it commit together or not at all. A write
    /// that rolls back takes this record with it, and its `failed` outcome
    /// is written after by `audit_outcome`, the one-outcome index holding.
    pub async fn audit_outcome_in(
        conn: &mut sqlx::PgConnection,
        first: &str,
    ) -> anyhow::Result<String> {
        let id: String = sqlx::query_scalar(OUTCOME)
            .bind(first)
            .bind("ok")
            .fetch_optional(&mut *conn)
            .await?
            .ok_or_else(|| anyhow::anyhow!("{first} is not a first record"))?;
        Ok(id)
    }

    /// **A `failed` outcome, inside the act's own transaction**, under the
    /// record's outcome lock as [`crate::store::commit`] takes it: for an act
    /// whose end is itself a failure, written with the row that says so.
    pub async fn audit_failed_in(
        conn: &mut sqlx::PgConnection,
        first: &str,
    ) -> anyhow::Result<String> {
        sqlx::query("SELECT pg_advisory_xact_lock($1, hashtext($2))")
            .bind(crate::store::commit::OUTCOME_LOCK_CLASS)
            .bind(first)
            .execute(&mut *conn)
            .await?;
        let id: String = sqlx::query_scalar(OUTCOME)
            .bind(first)
            .bind("failed")
            .fetch_optional(&mut *conn)
            .await?
            .ok_or_else(|| anyhow::anyhow!("{first} is not a first record"))?;
        Ok(id)
    }

    /// **Whether an `ok` outcome answers `first`**: the one read-back for
    /// every act whose `ok` outcome commits with it, where the commit's
    /// answer was lost. The audit is append-only, so no later act can erase
    /// what this reads.
    pub async fn outcome_landed(&self, first: &str) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM audit WHERE answers = $1 AND outcome = 'ok')",
        )
        .bind(first)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **A refusal at the first gate, as one record**, since nothing acted.
    /// The refusal names why, and no credential. **A caller whose refusal
    /// cannot be recorded answers with the server's failure**, logged at
    /// error, and never with the ordinary refusal: a refusal the audit lost
    /// would read as one it holds, as a first record that cannot be written
    /// already refuses its act.
    pub async fn audit_refusal(
        &self,
        principal: Principal<'_>,
        target: Target<'_>,
        action: &str,
        refusal: &str,
    ) -> anyhow::Result<String> {
        #[cfg(test)]
        if FAIL_REFUSAL.with(|f| f.replace(false)) {
            anyhow::bail!("a test fault refused the refusal's record");
        }
        let beside = principal.beside();
        let statement = beside.statement(&REFUSAL);
        let mut refused = sqlx::query_scalar::<_, String>(statement)
            .bind(principal.kind())
            .bind(principal.method())
            .bind(principal.claimed_author())
            .bind(target.kind())
            .bind(target.id())
            .bind(action)
            .bind(refusal)
            .bind(principal.person_id());
        if let Some(beside) = beside.value() {
            refused = refused.bind(*beside);
        }
        #[cfg(test)]
        if let Some(mut conn) = hold::statement(Point::Refusal, &self.pool, statement).await? {
            return Ok(refused.fetch_one(&mut *conn).await?);
        }
        let id: String = refused.fetch_one(&self.pool).await?;
        Ok(id)
    }
}
