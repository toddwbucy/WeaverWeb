//! conforms: web-gate-con-is-enrolled-at-the-loops-install
//! conforms: web-every-enrollment-of-one-agent-is-serialized
//!
//! **Gate-con enrolled at the loop's install** (Spec 7.4, 8.2, 2.12; the
//! loop's carry, child 5), on the operator's ruling of 2026-11-30: "setting
//! up GateCon is one of the last acts that the loop or installing the loop
//! does." The console's install is three asks on one admission: the
//! person's `install_loop`, then, where it answered `loop_installed` and the
//! row's gate reads `none`, `gate_request` and `gate_adopt`
//! (`weaver-admin-operator-contract` section 8.11 at WeaverAgent
//! `d18e1ec2`).
//!
//! **The two enrollment asks are the installing person's** (this
//! document's election, Spec 2.13): framed with their principal, recorded
//! as theirs, carried by their `install-loop` grant on the agent, since no
//! role names the two lines, and checked against admin-con's ceiling, which
//! must carry `gate-request` and `gate-adopt`, and its `gate` capability.
//! The server asks `show` alone as its own.
//!
//! **Between the two asks the console signs** gate-con's request, under
//! the authority lock as the pairing's step 3 signs admin-con's, and moves
//! the row's gate from `none` to `live` with the certificate's fingerprint
//! and the authority's in one audited write (`Store::enroll_gate_on`). Only
//! then does the certificate leave, as the gate plane's answer: the gate's
//! address and the server's name, the agent's name, identity and box, the
//! authority's certificate and gate-con's, and no admin-con certificate.
//! The server keeps the fingerprint alone, never a key.
//!
//! **A gate is enrolled once**: a row whose gate reads `live` or `revoked`
//! asks nothing, and the write refuses a gate that moved from `none` under
//! the row's lock. An adopt that does not answer `gate_adopted` leaves the
//! row's gate `live` with no config on the box as far as the console knows,
//! and the stop says so: from then on a revoke or a retirement alone moves
//! the gate.
//!
//! **A stop is said by its step** (issue #521): a page draws one fixed
//! sentence for the step, and why it stopped, which may hold the text of a
//! store's or a file's error, goes to the server's log alone ([`Why`]).
//!
//! **One enrollment of an agent at a time** (Spec 8.2; issue #522): the box
//! keeps one request, a request asked again replaces its key, and an adopt
//! against an earlier request is refused `key_mismatch`. Two enrollments
//! that interleave could so write a gate `live` whose adopt is refused,
//! each write right by the row it read. So an enrollment holds the agent's
//! [`EnrollmentLock`], kept in the server's memory, from before the row's
//! read to its end, whatever ends it. One that finds it held waits
//! [`LOCK_WAIT`] and then reads the row, which reads `live` where the first
//! enrolled; one that does not get it reads no row, asks nothing and says
//! so ([`Gate::AnotherEnrolling`]). The lock is memory: a restart ends
//! every enrollment in flight with its lock, and leaves what a stop at that
//! step leaves.

use crate::config::ServerConfig;
use crate::link::answer_file::AnswerFile;
use crate::link::authority::Authority;
use crate::link::frames::{Plane, VerbOutcome};
use crate::link::listener::{Act, Admission, Asker, GateAnswer, Listener, LoopInstall, VerbError};
use crate::link::register::{CredentialState, Enrolling, GateNotEnrolled};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::{AgentId, Store};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

/// **How long the enrollment waits for each of its two locks.** The
/// agent's enrollment lock first: another enrollment of the agent holding
/// it past this is not waited for longer, and this one asks nothing. Then
/// the authority lock: another register write holding it past this leaves
/// the gate `none`, and a later install enrolls it.
pub const LOCK_WAIT: Duration = Duration::from_secs(30);

/// **The enrollment locks the server holds**: one for each agent with an
/// enrollment in flight or waiting, and none for any other agent, so the
/// map is bounded by the enrollments admitted at once and keeps nothing of
/// a retired agent. An entry leaves with its last holder or waiter
/// ([`EnrollmentLock`]'s drop).
static ENROLLMENTS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(Default::default);

/// **An agent's enrollment lock, held** (Spec 8.2): one enrollment of an
/// agent at a time, from before its row is read to its end. It is the
/// server's memory alone, never the store's, so a restart holds none. A
/// dropped enrollment lets it go, and the next in line takes it in the
/// order it asked.
pub(crate) struct EnrollmentLock {
    agent: String,
    /// The agent's lock, which the map holds too while any enrollment of
    /// the agent holds or waits for it. `None` only in this handle's drop,
    /// which lets it go under the map's lock.
    lock: Option<Arc<tokio::sync::Mutex<()>>>,
    held: Option<tokio::sync::OwnedMutexGuard<()>>,
}

impl EnrollmentLock {
    /// **The agent's lock, waited for at most `wait`**: `None` where
    /// another enrollment of the agent held it throughout, in which case
    /// the caller reads no row and asks nothing. Two agents never wait for
    /// each other, each lock being its agent's own.
    pub(crate) async fn within(agent: &AgentId, wait: Duration) -> Option<EnrollmentLock> {
        // **The agent's own**: the lock is kept under the agent's identity.
        let name = agent.as_str().to_owned();
        let lock = ENROLLMENTS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(name.clone())
            .or_default()
            .clone();
        // **Counted from here**: this handle keeps the agent's entry while
        // the wait runs, and its drop takes the entry where no other
        // enrollment holds or waits, the wait's end included.
        let mut enrollment = EnrollmentLock {
            agent: name,
            lock: Some(lock.clone()),
            held: None,
        };
        let held = tokio::time::timeout(wait, lock.lock_owned()).await.ok()?;
        enrollment.held = Some(held);
        Some(enrollment)
    }

    /// Whether the server keeps a lock for `agent` now: an enrollment of
    /// it is in flight or waiting.
    #[cfg(test)]
    pub(crate) fn kept(agent: &AgentId) -> bool {
        ENROLLMENTS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(agent.as_str())
    }
}

impl Drop for EnrollmentLock {
    fn drop(&mut self) {
        // **The held lock first**, so the next in line takes it and this
        // enrollment's one handle left is its own.
        self.held = None;
        let mut locks = ENROLLMENTS.lock().unwrap_or_else(|e| e.into_inner());
        // **Then its own handle, under the map's lock.** Every enrollment
        // takes its handle and lets it go under that lock, so of two that
        // end together the later reads the map's handle alone and takes the
        // entry. Left to the field's own drop, which runs once this has
        // returned and the map's lock is free, each could count the other
        // and neither take it.
        drop(self.lock.take());
        if locks
            .get(&self.agent)
            .is_some_and(|kept| Arc::strong_count(kept) == 1)
        {
            locks.remove(&self.agent);
        }
        drop(locks);
        #[cfg(test)]
        if let Some(then) = AFTER_NEXT_DROP.with(|h| h.take()) {
            then();
        }
    }
}

// A test's lever on two enrollments that end together: it runs once, at
// the end of the next lock's drop on the thread that set it, when the map's
// lock is free and the handle's fields are not yet dropped.
#[cfg(test)]
thread_local! {
    pub(crate) static AFTER_NEXT_DROP: std::cell::Cell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::Cell::new(None) };
}

// A test's lever on the wait for the enrollment lock: the next enrollment
// on the thread that set it waits this long in place of `LOCK_WAIT`, so a
// test of the wait's end does not take 30 s. It fires once.
#[cfg(test)]
thread_local! {
    pub(crate) static NEXT_LOCK_WAIT: std::cell::Cell<Option<Duration>> =
        const { std::cell::Cell::new(None) };
}

/// The wait for the agent's enrollment lock: [`LOCK_WAIT`].
#[cfg(not(test))]
fn enrollment_wait() -> Duration {
    LOCK_WAIT
}

/// The wait for the agent's enrollment lock: [`LOCK_WAIT`], or a test's
/// own for the next enrollment on its thread.
#[cfg(test)]
fn enrollment_wait() -> Duration {
    NEXT_LOCK_WAIT.with(|w| w.take()).unwrap_or(LOCK_WAIT)
}

/// **The console, for an install that may enroll gate-con**: the listener
/// the asks go through, the store, and the authority and config it signs
/// and answers with.
pub struct Console<'a> {
    pub listener: &'a Listener,
    pub store: &'a Store,
    pub authority: &'a Authority,
    pub cfg: &'a ServerConfig,
}

/// **An install's answer and what came of gate-con.**
#[derive(Debug)]
pub struct Installed {
    pub outcome: VerbOutcome,
    pub gate: Gate,
}

/// **The step of the enrollment that stopped it**, split where the person's
/// next act differs, since a page says each in one fixed sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The row's read: nothing asked, and what the row reads is not known.
    Row,
    /// admin-con's ceiling lacks `gate-request` or `gate-adopt`: the row's
    /// gate still `none`.
    Ceiling,
    /// Too many asks open, or this ask in flight already: the row's gate
    /// still `none`.
    Busy,
    /// The person's session or their `install-loop` grant went since the
    /// install was asked: the row's gate still `none`.
    Grant,
    /// admin refused `gate_request`: the row's gate still `none`.
    Refused,
    /// The server could not record or send `gate_request`: the row's gate
    /// still `none`.
    Unasked,
    /// `gate_request` got no usable answer: the row's gate still `none`.
    Request,
    /// The request's own signature: the row's gate still `none`.
    Verify,
    /// The authority lock, held by another register write past the wait:
    /// the row's gate still `none`.
    AuthorityBusy,
    /// The authority the server loaded is not the one configured and on
    /// disk, or cannot be checked: the row's gate still `none`.
    Authority,
    /// The signature, the lock's own error, the first record or the row's
    /// write failed: the row's gate still `none`.
    Sign,
    /// The row changed under the enrollment, so its write was refused: this
    /// install wrote nothing, and what the row reads is not known here.
    Moved,
    /// The row's write answered unknown: the gate reads `none` or `live`.
    WriteUnknown,
    /// `gate_adopt`: the row's gate `live`, gate-con's config not laid as
    /// far as the console knows.
    Adopt,
}

/// **Why an enrollment stopped, for the server's log alone** (issue #521).
/// It may hold the text of a store's or a file's error, so it has no
/// `Display`, its `Debug` shows none of it, and nothing outside this module
/// reads it.
pub struct Why(String);

impl std::fmt::Debug for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Why(in the server's log)")
    }
}

#[cfg(test)]
impl Why {
    pub(crate) fn new(why: &str) -> Why {
        Why(why.to_owned())
    }

    pub(crate) fn text(&self) -> &str {
        &self.0
    }
}

/// **What came of gate-con at an install.**
#[derive(Debug)]
pub enum Gate {
    /// The install did not answer `loop_installed`: nothing of gate-con
    /// was asked.
    NotAsked,
    /// The row's gate was enrolled once already, `live` or `revoked`:
    /// nothing was asked.
    AlreadyEnrolled(CredentialState),
    /// admin-con did not state `gate`, its service speaking an earlier
    /// version of the contract: nothing was asked, and a later install
    /// enrolls it.
    NotCarried,
    /// Enrolled: the gate's certificate's fingerprint, which the row now
    /// holds, and the digest of the config the box laid.
    Enrolled {
        fingerprint: String,
        config_sha256: String,
    },
    /// Stopped at `step`, which a page says, and why, which it does not.
    Stopped { step: Step, why: Why },
    /// **The install was a hooks session's** (Spec 2.17): a session mints
    /// no credential, so nothing of gate-con was asked, and a person's own
    /// install on the agent page enrolls it.
    NotFromHooks,
    /// **Another enrollment of the agent held its lock past the wait**
    /// (Spec 8.2): this one read no row and asked nothing of gate-con, and
    /// what came of the other is its own install's to say.
    AnotherEnrolling,
}

impl Console<'_> {
    /// **A person's install of a saved loop, and gate-con after it** (Spec
    /// 7.4): one admission throughout, the install asked and answered as
    /// [`Listener::ask_as_person`] does, then the enrollment where
    /// the install answered exit 0, which the door has checked names the
    /// digest and the size sent. The install's own refusal is the answer.
    pub async fn install_loop(
        &self,
        asker: &Asker,
        agent: &AgentId,
        install: LoopInstall,
    ) -> Result<Installed, VerbError> {
        let admission = self
            .listener
            .admit_ask(&asker.person_id)
            .ok_or(VerbError::Shed)?;
        self.install_loop_admitted(admission, asker, agent, install)
            .await
    }

    /// [`Console::install_loop`] under an admission the caller took, so a
    /// page sheds before it reads or records anything (Spec 2.13).
    pub async fn install_loop_admitted(
        &self,
        admission: Admission,
        asker: &Asker,
        agent: &AgentId,
        install: LoopInstall,
    ) -> Result<Installed, VerbError> {
        let (admission, enqueued) = self
            .listener
            .ask_under(admission, asker, agent, Act::InstallLoop(install))
            .await;
        let outcome = enqueued?.answer().await?;
        Ok(self.installed(admission, asker, agent, outcome).await)
    }

    /// **What follows admin's answer to an install**: the enrollment where
    /// it answered exit 0, else none asked. The hooks' door waits for the
    /// answer itself, under its own bound (Spec 2.17), and goes on here.
    pub async fn installed(
        &self,
        admission: Option<Admission>,
        asker: &Asker,
        agent: &AgentId,
        outcome: VerbOutcome,
    ) -> Installed {
        if outcome.exit_code != Some(0) {
            return Installed {
                outcome,
                gate: Gate::NotAsked,
            };
        }
        let gate = self.enroll(admission, asker, agent).await;
        match &gate {
            Gate::Stopped { step, why } => {
                tracing::error!(
                    "{agent}: gate-con was not enrolled at the install ({step:?}): {}",
                    why.0
                );
            }
            Gate::AnotherEnrolling => tracing::warn!(
                "{agent}: gate-con was not asked at the install: another enrollment of the agent held its lock past the wait"
            ),
            _ => {}
        }
        Installed { outcome, gate }
    }

    /// **The enrollment after an install that answered `loop_installed`.**
    async fn enroll(&self, admission: Option<Admission>, asker: &Asker, agent: &AgentId) -> Gate {
        // **By a browser's session alone**, before the row is read or
        // anything is asked: the enrollment signs a credential, which no ask
        // of the hooks does (Spec 2.17's never-list), and a program asks
        // for nothing but a turn (Spec 2.18).
        if asker.session_id().is_none() {
            return Gate::NotFromHooks;
        }
        // **One enrollment of an agent at a time** (Spec 8.2), taken before
        // the row is read and held to every return below: the box keeps one
        // request, so a second enrollment asking its own between this one's
        // request and its adopt would replace the key this one's
        // certificate is over. One that waited reads the row only now, and
        // finds `live` where the first enrolled. One that did not get the
        // lock reads nothing and asks nothing.
        let Some(_enrolling) = EnrollmentLock::within(agent, enrollment_wait()).await else {
            return Gate::AnotherEnrolling;
        };
        let stop = |step, why: String| Gate::Stopped {
            step,
            why: Why(why),
        };
        let row = match self.store.agent(agent).await {
            Ok(Some(row)) => row,
            Ok(None) => return stop(Step::Row, "the agent's row is gone".into()),
            Err(e) => return stop(Step::Row, format!("the row could not be read: {e:#}")),
        };
        // **Once**: only a gate reading `none` is enrolled.
        if row.gate.state != CredentialState::None {
            return Gate::AlreadyEnrolled(row.gate.state);
        }
        if self.listener.takes_gates(agent) != Some(true) {
            return Gate::NotCarried;
        }
        // **Both lines, before anything is asked**: a ceiling carrying the
        // request and not the adoption would see the gate written `live`
        // and no config laid, and a later install would ask nothing. Each
        // ask is checked against the live ceiling again as it is asked.
        if self
            .listener
            .ceiling_carries(agent, &["gate-request", "gate-adopt"])
            != Some(true)
        {
            return stop(
                Step::Ceiling,
                "admin-con's ceiling does not carry both gate-request and gate-adopt, so nothing was asked"
                    .into(),
            );
        }
        let Some(admission) = admission.or_else(|| self.listener.admit_ask(&asker.person_id))
        else {
            return stop(Step::Busy, VerbError::Shed.to_string());
        };

        // 1. gate-con's key and request, made on the box.
        let (admission, enqueued) = self
            .listener
            .ask_under(admission, asker, agent, Act::GateRequest)
            .await;
        // **The admin credential the request is asked over**: the
        // connection's that answers it, compared with the row under its
        // lock at the write, so a pairing that replaced the box before or
        // after the row's read writes nothing.
        let mut asked_over = String::new();
        let outcome = match enqueued {
            Ok(enqueued) => {
                asked_over = enqueued.over.clone();
                enqueued.answer().await
            }
            Err(e) => Err(e),
        };
        let pem = match outcome {
            Ok(o) if o.exit_code == Some(0) => o
                .answer
                .as_ref()
                .and_then(|a| a.get("request"))
                .and_then(|r| r.as_str())
                .map(str::to_owned),
            Ok(o) => {
                return stop(
                    Step::Refused,
                    format!("admin refused it: {}", refusal_of(&o)),
                );
            }
            Err(e) => return stop(request_step(&e), e.to_string()),
        };
        // The door checked the answer names a request; a `None` here is
        // that check's defect.
        let Some(pem) = pem else {
            return stop(Step::Request, "its answer named no request".into());
        };

        // 2. The request's own signature, ECDSA P-256 with SHA-256 alone.
        let key = match crate::link::request::verify(&pem) {
            Ok(key) => key,
            Err(why) => return stop(Step::Verify, format!("the request was refused: {why:?}")),
        };

        // 3. Signed under the authority lock, and the row's gate moved from
        // `none` to `live` in one audited write.
        let (fingerprint, certificate) = match self
            .sign(asker, &row.agent_id, &row.name, &key, &asked_over)
            .await
        {
            Ok(signed) => signed,
            Err((step, why)) => return stop(step, why),
        };

        // 4. The gate plane's answer, adopted on the box.
        let answer = AnswerFile {
            server: self.cfg.gate_address().to_owned(),
            server_name: self.authority.server_name().to_owned(),
            agent: row.name.clone(),
            agent_id: row.agent_id.as_str().to_owned(),
            r#box: row.r#box.clone(),
            authority: self.authority.certificate_pem().to_owned(),
            gate: Some(certificate),
            admin: None,
        };
        let answer = match answer
            .text()
            .map_err(|e| format!("{e:#}"))
            .and_then(|text| GateAnswer::new(text.into_bytes()))
        {
            Ok(answer) => answer,
            Err(why) => return stop(Step::Adopt, adopt_stopped(&why)),
        };
        let Some(admission) = admission.or_else(|| self.listener.admit_ask(&asker.person_id))
        else {
            return stop(Step::Adopt, adopt_stopped(&VerbError::Shed.to_string()));
        };
        let (_admission, enqueued) = self
            .listener
            .ask_under(admission, asker, agent, Act::GateAdopt(answer))
            .await;
        let outcome = match enqueued {
            Ok(enqueued) => enqueued.answer().await,
            Err(e) => Err(e),
        };
        match outcome {
            Ok(o) if o.exit_code == Some(0) => {
                let config_sha256 = o
                    .answer
                    .as_ref()
                    .and_then(|a| a.get("sha256"))
                    .and_then(|s| s.as_str())
                    .unwrap_or_default()
                    .to_owned();
                Gate::Enrolled {
                    fingerprint,
                    config_sha256,
                }
            }
            Ok(o) => stop(
                Step::Adopt,
                adopt_stopped(&format!("admin refused it: {}", refusal_of(&o))),
            ),
            Err(e) => stop(Step::Adopt, adopt_stopped(&e.to_string())),
        }
    }

    /// **Step 3**: the authority lock, the authority checked against the
    /// config and the disk, the request signed as the gate plane's, and the
    /// row's write, its first record before it. Answers the fingerprint and
    /// the certificate, or the step that stopped it and why.
    async fn sign(
        &self,
        asker: &Asker,
        agent: &AgentId,
        name: &str,
        key: &crate::link::request::Verified,
        asked_over: &str,
    ) -> Result<(String, String), (Step, String)> {
        let Some(session_id) = asker.session_id() else {
            return Err((Step::Grant, "no session asked for it".to_owned()));
        };
        let end = tokio::time::Instant::now() + LOCK_WAIT;
        let mut lock = match self.store.authority_lock_by(end).await {
            Ok(Some(lock)) => lock,
            Ok(None) => {
                return Err((
                    Step::AuthorityBusy,
                    format!("the authority lock was held past {LOCK_WAIT:?} by another write"),
                ));
            }
            Err(e) => return Err((Step::Sign, format!("the authority lock: {e:#}"))),
        };
        // **The server signs under the authority it loaded**, so a rotation
        // on disk since its start is refused, as every register write
        // through the server refuses it.
        crate::link::verbs::name_agrees(self.cfg, self.authority)
            .and_then(|_| crate::link::verbs::authority_still_stands(self.cfg, self.authority))
            .map_err(|e| {
                (
                    Step::Authority,
                    format!("{e:#}; restart the server after a rotation"),
                )
            })?;
        let signed = self
            .authority
            .sign_client(name, Plane::Gate, key)
            .map_err(|e| (Step::Sign, format!("the signature: {e:#}")))?;
        let principal = Principal::Person {
            person_id: &asker.person_id,
            method: PersonMethod::Session,
        };
        let first = self
            .store
            .audit_first(principal, Target::Agent(agent.as_str()), "enroll-gate")
            .await
            .map_err(|e| {
                (
                    Step::Sign,
                    format!("the first record could not be written, nothing written: {e:#}"),
                )
            })?;
        let by = Enrolling {
            session_id,
            person: &asker.person_id,
            first: &first,
            store: self.store,
        };
        let written = crate::store::Store::enroll_gate_on(
            lock.connection(),
            by,
            agent,
            &signed.fingerprint,
            &self.authority.fingerprint(),
            asked_over,
        )
        .await;
        drop(lock);
        let failed = async |step: Step, why: String| {
            if let Err(e) = self.store.audit_outcome(&first, false).await {
                tracing::error!(
                    "{agent}: the enrollment's failed outcome could not be written: {e:#}"
                );
            }
            Err((step, why))
        };
        match written {
            Ok(Ok(())) => Ok((signed.fingerprint, signed.certificate_pem)),
            Ok(Err(not)) => {
                let step = match not {
                    GateNotEnrolled::AuthorityGone => Step::Grant,
                    GateNotEnrolled::NotNone
                    | GateNotEnrolled::AdminNotLive
                    | GateNotEnrolled::AdminReplaced => Step::Moved,
                };
                failed(
                    step,
                    format!("the row's write refused it: {}", not.reason()),
                )
                .await
            }
            Err(e) if e.is::<crate::store::commit::OutcomeUnknown>() => Err((
                Step::WriteUnknown,
                format!(
                    "the row's write answered unknown, so whether the gate reads live is unknown: {e:#}"
                ),
            )),
            Err(e) => {
                failed(
                    Step::Sign,
                    format!("the row's write failed, nothing written: {e:#}"),
                )
                .await
            }
        }
    }
}

/// **A stop at the adopt**, naming the way on: the row's gate reads `live`
/// with no config laid as far as the console knows.
fn adopt_stopped(why: &str) -> String {
    format!(
        "{why}; the row's gate reads live and gate-con's config was not laid as far as the console knows, and a revoke or a retirement alone moves the gate now"
    )
}

/// **The step of a `gate_request` that was not answered**, by what the
/// person does next.
fn request_step(refused: &VerbError) -> Step {
    match refused {
        VerbError::Busy | VerbError::Shed | VerbError::AlreadyAsked { .. } => Step::Busy,
        VerbError::OutsideCeiling { .. } => Step::Ceiling,
        VerbError::NoGrant | VerbError::NotGranted { .. } => Step::Grant,
        // The server's own store or audit, before anything was sent.
        VerbError::Server(_) | VerbError::Stalled | VerbError::Audit => Step::Unasked,
        _ => Step::Request,
    }
}

/// The kind of admin's refusal, for the log's words.
fn refusal_of(outcome: &VerbOutcome) -> String {
    outcome
        .answer
        .as_ref()
        .and_then(|a| a.get("kind"))
        .and_then(|k| k.as_str())
        .unwrap_or("a refusal of no kind")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A `gate_request` that got no answer stops at the step whose next act
    /// is the person's** (Spec 8.2; issue #521).
    ///
    /// Perturbation: say a store that failed as a request with no usable
    /// answer, and the page sends the person to the appliance.
    #[test]
    fn a_request_not_answered_stops_at_its_step() {
        for (refused, step) in [
            (VerbError::Busy, Step::Busy),
            (VerbError::Shed, Step::Busy),
            (
                VerbError::OutsideCeiling {
                    verb: "gate-request".into(),
                    ceiling: Vec::new(),
                },
                Step::Ceiling,
            ),
            (VerbError::NoGrant, Step::Grant),
            (
                VerbError::NotGranted {
                    verb: "install-loop".into(),
                },
                Step::Grant,
            ),
            (VerbError::Server("the store".into()), Step::Unasked),
            (VerbError::Stalled, Step::Unasked),
            (VerbError::Audit, Step::Unasked),
            (VerbError::NotConnected, Step::Request),
            (VerbError::Unanswered, Step::Request),
            (VerbError::Lost, Step::Request),
        ] {
            assert_eq!(request_step(&refused), step, "{refused:?}");
        }
    }
}
