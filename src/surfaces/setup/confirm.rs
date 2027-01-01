//! conforms: web-the-deployment-tuple-refuses-any-update-or-delete-and-a-setup-is-confirmed-once
//! conforms: web-the-members-the-box-is-laid-from-are-the-confirmed-tuples-and-none-stand-before-confirm
//! conforms: web-an-admin-write-runs-from-its-first-record-to-its-outcome-in-a-task-the-request-cannot-cancel
//! conforms: web-a-setup-with-no-adapters-pick-confirms-a-tuple-with-none
//! conforms: web-a-base-outside-the-closed-list-is-refused-at-confirm-naming-its-file-type-and-the-list
//! conforms: web-a-tuple-confirmed-before-the-precision-was-declared-stays-as-it-is-its-laying-carrying-no-file-type-and-every-tuple-written-from-migration-0065-names-one-of-the-list
//!
//! **Confirm, and Check the model** (Spec 6.2), a child of the setup pages'
//! module: the two writes the Workbench's Build step runs (Spec 6.6), each
//! with its own checks and its own record. `/setup/{setup}/confirm` and its
//! two fragments, the page this was, lead to that step.
//!
//! **Confirm** ([`confirm`]) takes the admin writes' order (Spec 2.13):
//!
//! 1. The form is parsed to its shape, the setup's version alone.
//! 2. The tuple's identity is minted.
//! 3. The admin gate writes its one refusal record.
//! 4. The setup must stand, open, and every member must be read. A member
//!    unread is refused, naming it and recording nothing. **The agent's
//!    admin connection must take the transfer** (Spec 6.2, step 2): not
//!    live, or taking none, is refused saying so, recording nothing, as is
//!    a post while the setup's transfer runs.
//! 5. In a task the request cannot cut: the first record, the transfer's
//!    row begun `running` (one per setup, step 5), the plan described for
//!    the agent's admin credential, and the transfer asked. The answer is
//!    given at once, and the Build step draws the transfer's progress.
//! 6. **The tuple is written only once the transfer's end is landed `done`**
//!    (step 4), every file on the models disk and matching: the audited
//!    write reads every member again inside its transaction, under the
//!    version the post named, re-checking the poster's live admin grant and
//!    that they are enabled but not their session (the election of
//!    2026-11-29), and writes the tuple from what it read, granting the
//!    poster `operator` on the paired agent in the same transaction where
//!    they hold none. Any other end writes the first record's
//!    `failed` outcome, and the setup stays open.
//!
//! **Check the model** ([`check`]) asks the person's own `check-model` once
//! the setup is confirmed, and keeps the answer's row.

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use super::workbench::Step;
use super::{MALFORMED_SETUP, Seams, declaration_read, declaration_state, landed_at, step_moved};
use crate::box_report::BoxReports;
use crate::link::listener::{TransferAskError, TransferOffer, VerbError};
use crate::link::transfers::{TransferAsk, TransferEnd};
use crate::store::Store;
use crate::store::admin::Refusal;
use crate::store::audit::Target;
use crate::store::identity::is_setup_id;
use crate::store::key::AgentId;
use crate::surfaces::admin::{fault, first_of, refused, settled, step_four, writer};
use crate::surfaces::gate::Session;

/// Confirm's action, as its audit records name it.
pub(super) const ACTION: &str = "setup confirm";

pub(super) fn routes() -> Router<Store> {
    // **The Confirm page is the Workbench's Build step** (Spec 6.6; the
    // operator's word of 2026-12-31): its addresses lead there, an old
    // page's poll too, and an old page's post writes and asks nothing.
    let moved = |Path(setup): Path<String>, headers: HeaderMap| async move {
        step_moved(&setup, &headers, Step::Build)
    };
    Router::new()
        .route("/setup/{setup}/confirm/check", get(moved).post(moved))
        .route("/setup/{setup}/confirm/transfer", get(moved))
        .route("/setup/{setup}/confirm", get(moved).post(moved))
}

/// **The two writes by themselves, for the tests alone**: each handler's own
/// answer, which the Build step's task otherwise reads and draws.
#[cfg(all(test, feature = "passkeys"))]
pub(super) fn alone(seams: &Seams) -> Router<Store> {
    use axum::extract::{Form, State};
    use axum::routing::post;
    let (confirm_seams, check_seams) = (seams.clone(), seams.clone());
    Router::new()
        .route(
            "/test/setup/{setup}/confirm",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(setup): Path<String>,
                      Form(fields): Form<Vec<(String, String)>>| {
                    let seams = confirm_seams.clone();
                    async move { confirm(store, &seams, headers, &setup, fields).await }
                },
            ),
        )
        .route(
            "/test/setup/{setup}/check",
            post(
                move |State(store): State<Store>, headers: HeaderMap, Path(setup): Path<String>| {
                    let seams = check_seams.clone();
                    async move { check(store, &seams, headers, &setup).await }
                },
            ),
        )
}

/// **How far a running copy is, every file in one bar** (Spec 6.6), as
/// admin-con last sent it; none before its first word, whose files are none.
pub(super) fn copied(
    seams: &Seams,
    setup: &crate::store::setup::Setup,
    t: &crate::store::transfer::Transfer,
) -> Option<super::models::Progress> {
    let agent = setup.paired.as_ref()?.0.parse::<AgentId>().ok()?;
    let (_, files) = seams
        .transfers
        .progress(&agent)
        .filter(|(transfer, _)| *transfer == t.transfer_id && t.state == "running")
        .filter(|(_, files)| !files.is_empty())?;
    let sum = |of: fn(&(u64, u64)) -> u64, all: &[(u64, u64)]| {
        all.iter().map(of).fold(0u64, u64::saturating_add)
    };
    let all: Vec<(u64, u64)> = files.iter().map(|f| (f.done, f.bytes)).collect();
    Some(super::models::Progress::of(
        sum(|f| f.0.min(f.1), &all),
        sum(|f| f.1, &all),
    ))
}

// ---- Confirm ----

/// **Confirm's form parsed to its shape**: the setup's version, alone.
fn confirm_ask(fields: &[(String, String)]) -> Result<i64, String> {
    match fields {
        [(name, version)] if name == "version" => version
            .trim()
            .parse::<i64>()
            .ok()
            .filter(|v| *v >= 1)
            .ok_or_else(|| "a setup's version is 1 at least".to_owned()),
        _ => Err(
            "Confirm takes the setup's version alone: the tuple is read from the members' sources, never from the form"
                .to_owned(),
        ),
    }
}

pub(super) async fn confirm(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
    fields: Vec<(String, String)>,
) -> Response {
    if !is_setup_id(setup_id) {
        return (StatusCode::BAD_REQUEST, MALFORMED_SETUP).into_response();
    }
    let version = match confirm_ask(&fields) {
        Ok(version) => version,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let tuple_id = match store.mint_key("dt").await {
        Ok(tuple_id) => tuple_id,
        Err(e) => return fault(e),
    };
    let target = Target::Setup(setup_id);
    let session = match writer(&store, &seams.policy, &headers, target, ACTION).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let setup = match store.setup(setup_id).await {
        Ok(Some(setup)) => match declaration_state(&setup) {
            Ok(()) => setup,
            Err(refusal) => return refused(&refusal),
        },
        Ok(None) => return refused(&Refusal::NoSuchSetup),
        Err(e) => return fault(e),
    };
    // **A stale page asks no transfer** (the fix round of 2026-11-30): the
    // version is checked here, with no record, as a member unread is, so a
    // page read before the setup moved does not run a copy of every file
    // to a refusal at its end. The tuple's write checks it again.
    if setup.version != version {
        return refused(&Refusal::Stale);
    }
    match store.members(&setup, seams.boxes.as_ref()).await {
        Ok(members) => {
            if let Err(unread) = members.tuple() {
                return refused(&Refusal::Unconfirmable(unread.join(", ")));
            }
        }
        Err(e) => return fault(e),
    }
    // **The transfer must be takeable** (Spec 6.2, step 2), refused with no
    // record before the first, as a member unread is.
    let Some(agent) = setup
        .paired
        .as_ref()
        .and_then(|(agent, _)| agent.parse::<AgentId>().ok())
    else {
        return refused(&Refusal::SetupUnpaired);
    };
    match seams.transfers.offer(&agent) {
        TransferOffer::Offered => {}
        TransferOffer::NotConnected => return refused(&Refusal::AdminLinkDown),
        TransferOffer::NotOffered(word) => return refused(&Refusal::TransferNotOffered(word)),
    }
    // **One transfer per setup** (step 5): a post while one runs is refused
    // here with no record; the row's index refuses a post that races it.
    match store.transfer_of(setup_id).await {
        Ok(Some(t)) if t.state == "running" => return refused(&Refusal::TransferRunning),
        Ok(_) => {}
        Err(e) => return fault(e),
    }
    let transfer_id = match store.mint_key("tr").await {
        Ok(transfer_id) => transfer_id,
        Err(e) => return fault(e),
    };
    let (setup_id, boxes, transfers) = (
        setup_id.to_owned(),
        seams.boxes.clone(),
        seams.transfers.clone(),
    );
    step_four(&seams.policy, async move {
        let first = match first_of(&store, &session, Target::Setup(&setup_id), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let asked = ask(
            &store,
            transfers.as_ref(),
            &session,
            &agent,
            &setup_id,
            &transfer_id,
        )
        .await;
        let end = match asked {
            Ok(Ok(end)) => end,
            Ok(Err(refusal)) => {
                let written: anyhow::Result<Result<(), Refusal>> = Ok(Err(refusal));
                settled(&store, &first, &written).await;
                return landed_at(written, &Step::Build.href(&setup_id));
            }
            Err(e) => {
                let written: anyhow::Result<Result<(), Refusal>> = Err(e);
                settled(&store, &first, &written).await;
                return landed_at(written, &Step::Build.href(&setup_id));
            }
        };
        // **The page answers at once** (step 3); the tuple waits for the
        // transfer's end in a task of its own, which nothing cuts.
        let finishing = Finishing {
            store: store.clone(),
            session,
            first,
            setup_id: setup_id.clone(),
            version,
            tuple_id,
            transfer_id,
            boxes,
        };
        tokio::spawn(finishing.after(end));
        landed_at(Ok(Ok(())), &Step::Build.href(&setup_id))
    })
    .await
}

/// **The transfer begun and asked** (Spec 6.2, step 2), the first record
/// already written: the plan described for the agent's admin credential;
/// the row begun `running`, refused where one runs; the ask. **Every read
/// is made before the row is begun** (#276's review), so a read the store
/// refuses, or a plan that cannot be described, leaves no running row; a
/// transfer begun and not asked is ended, written again until it lands.
async fn ask(
    store: &Store,
    transfers: &dyn TransferAsk,
    session: &Session,
    agent: &AgentId,
    setup_id: &str,
    transfer_id: &str,
) -> anyhow::Result<Result<tokio::sync::oneshot::Receiver<TransferEnd>, Refusal>> {
    let Some(fingerprint) = store.admin_fingerprint(agent).await? else {
        return Ok(Err(Refusal::TransferNotAsked(
            "the agent is not in the register".to_owned(),
        )));
    };
    let described = match store.described(agent, &fingerprint).await? {
        Ok(described) => described,
        Err(refusal) => {
            return Ok(Err(Refusal::TransferNotAsked(format!(
                "the setup could not be described: {}",
                refusal.as_str()
            ))));
        }
    };
    if store
        .begin_transfer(transfer_id, setup_id, &session.person_id)
        .await?
        .is_err()
    {
        return Ok(Err(Refusal::TransferRunning));
    }
    match transfers.ask(agent, setup_id, transfer_id, described) {
        Ok(end) => Ok(Ok(end)),
        Err(e) => {
            let refusal = match e {
                TransferAskError::NotConnected => Refusal::AdminLinkDown,
                TransferAskError::NotOffered(word) => Refusal::TransferNotOffered(word),
                TransferAskError::Running => Refusal::TransferRunning,
            };
            store
                .end_transfer_until_landed(transfer_id, &refusal.to_string())
                .await;
            Ok(Err(refusal))
        }
    }
}

/// **What the tuple's write waits on the transfer's end with.**
struct Finishing {
    store: Store,
    session: Session,
    first: String,
    setup_id: String,
    version: i64,
    tuple_id: String,
    transfer_id: String,
    boxes: std::sync::Arc<dyn BoxReports>,
}

impl Finishing {
    /// **The transfer's end, then the tuple or the refusal** (Spec 6.2,
    /// step 4): the tuple is written only where the transfer's row, as the
    /// end landed it, is `done`; otherwise the first record's outcome is
    /// `failed` and the setup stays open.
    async fn after(self, end: tokio::sync::oneshot::Receiver<TransferEnd>) {
        let store = &self.store;
        let heard = end.await;
        let landed = match heard {
            Ok(_) => match store.transfer_state(&self.transfer_id).await {
                Ok(landed) => landed,
                Err(e) => {
                    tracing::error!("transfer {}: its end was not read: {e:#}", self.transfer_id);
                    None
                }
            },
            Err(_) => {
                let why = "the transfer's waiter was dropped before its end";
                store
                    .end_transfer_until_landed(&self.transfer_id, why)
                    .await;
                None
            }
        };
        let done = landed.as_ref().is_some_and(|l| l.state == "done");
        let written = match landed {
            Some(landed) if landed.state == "done" => {
                store
                    .confirm(
                        &self.session.person_id,
                        &self.first,
                        &self.setup_id,
                        self.version,
                        &self.tuple_id,
                        self.boxes.as_ref(),
                    )
                    .await
            }
            Some(landed) => {
                Ok(Err(Refusal::TransferFailed(landed.reason.unwrap_or_else(
                    || format!("the transfer ended {}", landed.state),
                ))))
            }
            None => Ok(Err(Refusal::TransferFailed(
                "its end could not be read".to_owned(),
            ))),
        };
        if let Ok(Err(refusal)) = &written {
            tracing::info!("setup {}: Confirm wrote no tuple: {refusal}", self.setup_id);
        }
        // **A refusal after `done` reaches the page** (the fix round of
        // 2026-11-30): it is recorded on the transfer's row, which the pane
        // draws with the way back. A failed or ended transfer's row already
        // says why.
        if done
            && let Ok(Err(refusal)) = &written
            && let Err(e) = store
                .refuse_tuple(&self.transfer_id, &refusal.to_string())
                .await
        {
            tracing::error!(
                "transfer {}: the tuple's refusal was not recorded: {e:#}",
                self.transfer_id
            );
        }
        settled(store, &self.first, &written).await;
    }
}

// ---- Check the model ----

/// **A check that did not pass, in one text** (Spec 6.6): what it found in
/// a plain sentence, what to do, and the appliance's own words last.
pub(super) fn check_said(check: &crate::store::model_check::ModelCheck) -> String {
    use crate::store::model_check::{CheckOutcome, mismatch_words, reason_said};
    let again = "Press Check the model to ask again.";
    match &check.outcome {
        CheckOutcome::Checked { .. } => "The model was checked.".to_owned(),
        CheckOutcome::Mismatch {
            check: which,
            declared,
            found,
            path,
        } => {
            let differs = if which == "file-type" {
                "file type"
            } else {
                "SHA-256"
            };
            let (declared, found) = mismatch_words(which, declared, found);
            format!(
                "The model's copy on the appliance is not the one you picked: its {differs} differs. Checking again reads the same file: make another agent, so the model is copied again. File: {path}. Picked: {declared}. Found: {found}. The appliance's words: model_mismatch ({which})."
            )
        }
        CheckOutcome::Unread { path, reason } => {
            let why = reason_said(reason).map_or(String::new(), |said| format!(": {said}"));
            format!(
                "The appliance could not read the model's copy{why}. {again} File: {path}. The appliance's words: model_unread ({reason})."
            )
        }
        CheckOutcome::Refused(words) => {
            format!("The appliance refused the check. {again} The appliance's words: {words}.")
        }
        CheckOutcome::Fault(words) => {
            format!("The check broke off before it ended. {again} What is known: {words}.")
        }
        CheckOutcome::Unknown(words) => {
            format!("How the check ended is not known. {again} What is known: {words}.")
        }
    }
}

/// **How many times a check's row is written** before its failure is
/// logged and the place given up, and the first pause between tries,
/// doubled after each: 1, 2, 4 and 8 seconds, 15 in all.
const KEEP_TRIES: u32 = 5;
const KEEP_PAUSE: std::time::Duration = std::time::Duration::from_secs(1);

/// **Check the model, asked** (Spec 6.2, step 1): the person's own
/// `check-model` through the held ask, once the setup is confirmed. The
/// tuple's place is taken first, so a second post while one runs is refused
/// with nothing asked; the answer is awaited in a task the request cannot
/// cut, which keeps its row and then gives the place up. The post answers
/// at once, to the Build step, which draws the check running.
pub(super) async fn check(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
) -> Response {
    if !is_setup_id(setup_id) {
        return (StatusCode::BAD_REQUEST, MALFORMED_SETUP).into_response();
    }
    let (session, setup) = match declaration_read(&store, seams, &headers, setup_id).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    if setup.state != "confirmed" {
        return (
            StatusCode::CONFLICT,
            "the model is checked once the setup is confirmed: press Build it first",
        )
            .into_response();
    }
    let tuple_id = match store.deployment_tuple(setup_id).await {
        Ok(Some(c)) => c.tuple_id,
        Ok(None) => {
            return fault(anyhow::anyhow!(
                "the setup {setup_id} is confirmed and holds no tuple"
            ));
        }
        Err(e) => return fault(e),
    };
    let Some(agent) = setup
        .paired
        .as_ref()
        .and_then(|(agent, _)| agent.parse::<AgentId>().ok())
    else {
        return fault(anyhow::anyhow!(
            "the setup {setup_id} names no paired agent"
        ));
    };
    // **A check is of the agent's tuple alone** (CodeRabbit on #400): it
    // reads the declaration the box holds now, which the agent's latest
    // confirmed setup laid, so a superseded setup's page asks nothing, as
    // the load's gate reads the latest tuple alone.
    match store.agent_tuple(agent.as_str()).await {
        Ok(Some((latest, _))) if latest == tuple_id => {}
        Ok(_) => {
            return (
                StatusCode::CONFLICT,
                "a later setup of this agent is confirmed, so its declaration on the box is that setup's: check the model on that setup's Build step",
            )
                .into_response();
        }
        Err(e) => return fault(e),
    }
    let Some(place) = seams.checking.start(&tuple_id) else {
        return (
            StatusCode::CONFLICT,
            "a check of this tuple runs: its outcome is drawn here when it lands",
        )
            .into_response();
    };
    let asker =
        crate::link::listener::Asker::session(session.session_id, session.person_id.clone());
    // **The ask and its answer's keeping are one task a dropped request
    // cannot cut** (Spec 2.13; CodeRabbit on #400): the request waits for
    // the ask's enqueue alone, and a client gone before it is answered
    // still has its check's row kept and the place given up.
    let (enqueued, admitted) = tokio::sync::oneshot::channel();
    let checks = seams.checks.clone();
    let person = session.person_id.clone();
    tokio::spawn(async move {
        let asked = match checks.ask(asker, agent.clone()).await {
            Ok(asked) => asked,
            Err(refusal) => {
                drop(place);
                let _ = enqueued.send(Err(refusal));
                return;
            }
        };
        let _ = enqueued.send(Ok(()));
        let (first, at) = (asked.first, asked.at);
        let answer = asked.answer.await;
        let (exit, outcome) = crate::store::model_check::CheckOutcome::of(&answer);
        // **The row's write is tried again** (CodeRabbit on #400): it is
        // keyed by the ask's first record, so a write that landed is never
        // written twice, and a store that comes back within the tries keeps
        // the answer rather than leaving an older row standing. The place
        // is held through them, so the pane draws the check running.
        let mut tries = 0u32;
        loop {
            match store
                .keep_model_check(
                    &first,
                    &tuple_id,
                    agent.as_str(),
                    &person,
                    at,
                    exit,
                    &outcome,
                )
                .await
            {
                Ok(()) => break,
                Err(e) if tries + 1 < KEEP_TRIES => {
                    tries += 1;
                    tracing::warn!(
                        "{agent}: the check {first} answered and its row was not kept, try {tries}: {e:#}"
                    );
                    tokio::time::sleep(KEEP_PAUSE * 2u32.pow(tries - 1)).await;
                }
                Err(e) => {
                    tracing::error!(
                        "{agent}: the check {first} answered and its row was not kept after {KEEP_TRIES} tries: {e:#}"
                    );
                    // Before the place is given up, so no read between them
                    // draws the older row.
                    store.check_not_kept(&tuple_id);
                    break;
                }
            }
        }
        drop(place);
    });
    match admitted.await {
        Ok(Ok(())) => {}
        Ok(Err(refusal)) => {
            return match refusal {
                // **Shed before anything was sent** (CodeRabbit on #400):
                // the server holds as many asks as it takes, or the
                // person's share of them, as a verb's post answers it.
                VerbError::Shed => (
                    StatusCode::SERVICE_UNAVAILABLE,
                    format!("the check was not asked: {refusal}; ask it again shortly"),
                )
                    .into_response(),
                refusal => match crate::surfaces::reading::refusal_status(&refusal) {
                    StatusCode::NOT_FOUND => (
                        StatusCode::FORBIDDEN,
                        "you hold no role on the agent, so the check was not asked",
                    )
                        .into_response(),
                    StatusCode::INTERNAL_SERVER_ERROR => fault(anyhow::Error::new(refusal)),
                    status => {
                        (status, format!("the check was not asked: {refusal}")).into_response()
                    }
                },
            };
        }
        Err(_) => return fault(anyhow::anyhow!("the check's task ended before its ask")),
    }
    (
        StatusCode::SEE_OTHER,
        [(axum::http::header::LOCATION, Step::Build.href(setup_id))],
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::confirm_ask;

    /// **Confirm takes the version alone**: any member posted beside it, a
    /// version given twice and a version out of its shape are refused.
    #[test]
    fn confirm_takes_the_version_alone() {
        let f = |pairs: &[(&str, &str)]| {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect::<Vec<_>>()
        };
        assert_eq!(confirm_ask(&f(&[("version", "4")])), Ok(4));
        for refused in [
            f(&[]),
            f(&[("version", "0")]),
            f(&[("version", "x")]),
            f(&[("version", "4"), ("version", "4")]),
            f(&[("version", "4"), ("devices", "0")]),
            f(&[("context_length", "1"), ("version", "4")]),
        ] {
            assert!(confirm_ask(&refused).is_err(), "{refused:?}");
        }
    }
}
