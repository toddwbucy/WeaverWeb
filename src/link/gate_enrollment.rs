//! conforms: web-gate-con-is-enrolled-at-the-loops-install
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
//! and the stop says so: from then on the register's verbs alone move the
//! gate.

use crate::config::ServerConfig;
use crate::link::authority::Authority;
use crate::link::frames::{Plane, VerbOutcome};
use crate::link::key_config::AnswerFile;
use crate::link::listener::{Act, Admission, Asker, GateAnswer, Listener, LoopInstall, VerbError};
use crate::link::register::{CredentialState, Enrolling};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::{AgentId, Store};
use std::time::Duration;

/// **How long the enrollment waits for the authority lock**: another
/// register write holding it past this leaves the gate `none`, and a later
/// install enrolls it.
pub const LOCK_WAIT: Duration = Duration::from_secs(30);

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

/// **The step of the enrollment that stopped it.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The row's read.
    Row,
    /// `gate_request`: the row's gate still `none`.
    Request,
    /// The request's own signature: the row's gate still `none`.
    Verify,
    /// The signature and the row's write: the row's gate `none` unless the
    /// write's outcome is unknown.
    Sign,
    /// `gate_adopt`: the row's gate `live`, gate-con's config not laid as
    /// far as the console knows.
    Adopt,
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
    /// Stopped at `step`, and why.
    Stopped { step: Step, why: String },
    /// **The install was a hooks session's** (Spec 2.17): a session mints
    /// no credential, so nothing of gate-con was asked, and a person's own
    /// install on the agent page enrolls it.
    NotFromHooks,
}

impl Console<'_> {
    /// **A person's install of a saved loop, and gate-con after it** (Spec
    /// 7.4): one admission throughout, the install asked and answered as
    /// [`Listener::install_loop_for_person`] does, then the enrollment where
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
        if let Gate::Stopped { step, why } = &gate {
            tracing::error!("{agent}: gate-con was not enrolled at the install ({step:?}): {why}");
        }
        Installed { outcome, gate }
    }

    /// **The enrollment after an install that answered `loop_installed`.**
    async fn enroll(&self, admission: Option<Admission>, asker: &Asker, agent: &AgentId) -> Gate {
        // **Never from the hooks**, before the row is read or anything is
        // asked: the enrollment signs a credential, which no session's ask
        // does (Spec 2.17's never-list).
        if asker.hooks.is_some() {
            return Gate::NotFromHooks;
        }
        let stop = |step, why: String| Gate::Stopped { step, why };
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
                Step::Request,
                "admin-con's ceiling does not carry both gate-request and gate-adopt, so nothing was asked"
                    .into(),
            );
        }
        let Some(admission) = admission.or_else(|| self.listener.admit_ask(&asker.person_id))
        else {
            return stop(Step::Request, VerbError::Shed.to_string());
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
                    Step::Request,
                    format!("admin refused it: {}", refusal_of(&o)),
                );
            }
            Err(e) => return stop(Step::Request, e.to_string()),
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
            Err(why) => return stop(Step::Sign, why),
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
    /// the certificate, or why nothing stands.
    async fn sign(
        &self,
        asker: &Asker,
        agent: &AgentId,
        name: &str,
        key: &crate::link::request::Verified,
        asked_over: &str,
    ) -> Result<(String, String), String> {
        let end = tokio::time::Instant::now() + LOCK_WAIT;
        let mut lock = match self.store.authority_lock_by(end).await {
            Ok(Some(lock)) => lock,
            Ok(None) => {
                return Err(format!(
                    "the authority lock was held past {LOCK_WAIT:?} by another write"
                ));
            }
            Err(e) => return Err(format!("the authority lock: {e:#}")),
        };
        // **The server signs under the authority it loaded**, so a rotation
        // on disk since its start is refused, as every register write
        // through the server refuses it.
        crate::link::verbs::name_agrees(self.cfg, self.authority)
            .and_then(|_| crate::link::verbs::authority_still_stands(self.cfg, self.authority))
            .map_err(|e| format!("{e:#}; restart the server after a rotation"))?;
        let signed = self
            .authority
            .sign_client(name, Plane::Gate, key)
            .map_err(|e| format!("the signature: {e:#}"))?;
        let principal = Principal::Person {
            person_id: &asker.person_id,
            method: PersonMethod::Session,
        };
        let first = self
            .store
            .audit_first(principal, Target::Agent(agent.as_str()), "enroll-gate")
            .await
            .map_err(|e| {
                format!("the first record could not be written, nothing written: {e:#}")
            })?;
        let by = Enrolling {
            session_id: asker.session_id,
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
        let failed = async |why: String| {
            if let Err(e) = self.store.audit_outcome(&first, false).await {
                tracing::error!(
                    "{agent}: the enrollment's failed outcome could not be written: {e:#}"
                );
            }
            Err(why)
        };
        match written {
            Ok(Ok(())) => Ok((signed.fingerprint, signed.certificate_pem)),
            Ok(Err(not)) => failed(format!("the row's write refused it: {}", not.reason())).await,
            Err(e) if e.is::<crate::store::commit::OutcomeUnknown>() => Err(format!(
                "the row's write answered unknown, so whether the gate reads live is unknown: {e:#}"
            )),
            Err(e) => failed(format!("the row's write failed, nothing written: {e:#}")).await,
        }
    }
}

/// **A stop at the adopt**, naming the way on: the row's gate reads `live`
/// with no config laid as far as the console knows.
fn adopt_stopped(why: &str) -> String {
    format!(
        "{why}; the row's gate reads live and gate-con's config was not laid as far as the console knows, and the register's verbs alone move the gate now"
    )
}

/// The kind of admin's refusal, for the stop's words.
fn refusal_of(outcome: &VerbOutcome) -> String {
    outcome
        .answer
        .as_ref()
        .and_then(|a| a.get("kind"))
        .and_then(|k| k.as_str())
        .unwrap_or("a refusal of no kind")
        .to_owned()
}
