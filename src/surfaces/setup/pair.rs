//! conforms: web-the-pairing-page-reads-an-entry-in-crockfords-form-and-a-malformed-entry-is-no-miss
//! conforms: web-on-unknown-the-pairing-page-shows-what-the-write-made
//! conforms: web-a-code-that-matches-another-waiting-appliance-and-not-the-chosen-one-is-a-miss-one-refusal-record-and-writes-no-setup
//! conforms: web-a-name-an-open-setup-holds-is-refused-on-new-agent-before-any-code-is-compared
//! conforms: web-new-agents-entry-runs-from-its-comparison-to-its-outcome-in-a-task-the-request-cannot-cancel
//! conforms: web-a-name-a-live-agent-holds-on-the-appliances-machine-is-said-beside-the-name-before-its-code-is-spent
//! conforms: web-a-malformed-entry-on-new-agent-is-drawn-back-into-the-page-with-no-record
//! conforms: web-on-an-unknown-outcome-new-agent-draws-the-registers-live-rows-holding-the-name
//!
//! **The Pair page's waiting box and the code's entry** (Spec 8.2, 6.2).
//! The pane lists the boxes waiting, each by the name it claims, its peer
//! address and its wait, marked as the box's claim, beside the console's
//! fingerprint in four rows of four groups, as the appliance's setup script
//! shows it, the fingerprint's confirmation and the code's field, and
//! the register's live rows holding the setup's name, each by its box and
//! its live credentials' fingerprints as the register keeps them. **Those
//! rows are what a pairing's write made**, whether its answer was lost or
//! not, so the page never shows the answer's fingerprints in their place.
//!
//! **The entry takes the admin writes' order** (Spec 2.13): the setup's
//! identity and the code read to their shapes, an entry that is not ten
//! characters of the code's alphabet answered as malformed with no record
//! and no miss, and the confirmation required; then the admin gate with
//! its one refusal record; the setup and a replaced row resolved, unknown
//! answered as not found with no record; then the setup in its pairing
//! step and its field open, each refusal one record; then the code
//! compared with each waiting connection's, **a miss one refusal record
//! naming the setup and never the code**, counted on the setup row; and on
//! a match the first record of `pair` or `replace box`, whose target is the
//! agent row, and the exchange in a task a dropped request cannot cut.
//!
//! **New agent's entry takes the same order** (Spec 8.2, 2.13; the brief of
//! 2026-11-25): the name to the start page's rule, the appliance's handle,
//! the code and the confirmation read to their shapes, refused with no
//! record; the admin gate with its one refusal record; the name free of an
//! open setup, one refusal record where it is not; the appliance
//! resolved among the waiting, gone answered with no record; the name free
//! of a live agent on the machine it claims to be, one refusal record where
//! it is not, said beside the name; then the
//! chosen connection's code compared alone, **a miss one refusal record
//! naming the setup the post would make**, the last of `pairing::TRIES`
//! closing that connection; and on a match the exchange, whose write makes
//! the setup with the row. **A miss writes no setup.**

use std::sync::Arc;

use chrono::Utc;

use crate::link::authority::Authority;
use crate::link::listener::Listener;
use crate::link::pair_code::grouped;
use crate::link::register::Agent;
use crate::store::Store;
use crate::store::setup::Setup;

use super::Seams;

/// **The enrollment's seams** (Spec 8.2): the link's listener, whose boxes
/// wait and whose waiting connections an entry is compared with, and the
/// authority the server loaded, whose fingerprint the page shows and which
/// signs at an exchange.
#[derive(Clone)]
pub struct Enrollment {
    pub listener: Listener,
    pub authority: Arc<Authority>,
}

/// A waiting box as the page lists it, marked as the box's claim.
pub(super) struct WaitingView {
    pub claim: String,
    pub peer: String,
    pub waited: String,
    /// The box dialed from a loopback address, the console's own machine,
    /// and the checkbox says virtual machine: the page warns and never
    /// refuses (Spec 8.2).
    pub loopback: bool,
}

/// A live register row holding the setup's name, as the page draws it.
pub(super) struct RowView {
    pub agent_id: String,
    pub r#box: String,
    pub gate: String,
    pub admin: String,
    /// The row's status (Spec 2.14), none for a row with no live plane.
    pub presence: Option<crate::surfaces::Presence>,
}

/// **What is said beside the name** where an agent `name` stands on the
/// machine the appliance `box` claims to be (Spec 8.2). The two together name
/// a live row, so the pairing would be refused; a new agent takes a new name,
/// and no retire of the one that stands is offered here.
fn taken_said(name: &str, r#box: &str) -> String {
    format!(
        "An agent named {name} on the machine {box} exists already. Give this one another name."
    )
}

/// Whether a live row holds `name` on `box`, with what is said of it.
async fn taken(store: &Store, name: &str, r#box: &str) -> anyhow::Result<Option<String>> {
    let rows = store.live_rows_named(name).await?;
    Ok(rows
        .iter()
        .any(|row| row.r#box == r#box)
        .then(|| taken_said(name, r#box)))
}

/// **What is said of a name as it is typed** for the appliance claiming
/// `box`: what the entry would refuse it for, before any code is spent. A
/// name not of the rule's shape says nothing, since it may not be typed to
/// its end.
pub(super) async fn said_of(store: &Store, name: &str, r#box: &str) -> anyhow::Result<String> {
    let Ok(name) = crate::store::setup::agent_name(name.trim()) else {
        return Ok(String::new());
    };
    Ok(taken(store, name, r#box).await?.unwrap_or_default())
}

/// The answer to a code's entry, drawn above the page.
pub(super) struct Entered {
    pub status: &'static str,
    pub words: String,
    /// The box was refused `box_and_name_live`, so the register's retire
    /// is offered (Spec 8.2, step 1).
    pub retire: bool,
}

/// **The waiting box's pane** as drawn.
pub(super) struct PairPane {
    /// The enrollment is served: false draws the pane held.
    pub live: bool,
    pub status: &'static str,
    /// The console's fingerprint, the authority's, in four rows of four
    /// groups of four, as the appliance's setup script shows it, so the two
    /// are compared row by row.
    pub fingerprint: Vec<String>,
    pub waiting: Vec<WaitingView>,
    /// The setup is in its pairing step, so the field is drawn.
    pub in_step: bool,
    /// The row the pairing linked and which write it was.
    pub paired: Option<(String, String)>,
    /// Until when five misses close the field.
    pub closed_until: Option<String>,
    pub rows: Vec<RowView>,
    pub entered: Option<Entered>,
}

fn credential(c: &crate::link::register::Credential) -> String {
    match c.state {
        crate::link::register::CredentialState::Live => {
            grouped(c.fingerprint.as_deref().unwrap_or_default())
        }
        crate::link::register::CredentialState::Revoked => "revoked".to_owned(),
        crate::link::register::CredentialState::None => "not enrolled".to_owned(),
    }
}

/// The register's live rows holding `name`, as the page draws them.
pub(super) fn rows_of(rows: &[Agent]) -> Vec<RowView> {
    rows.iter()
        .map(|row| RowView {
            agent_id: row.agent_id.as_str().to_owned(),
            r#box: row.r#box.clone(),
            gate: credential(&row.gate),
            admin: credential(&row.admin),
            presence: crate::surfaces::presence(row),
        })
        .collect()
}

/// **A fingerprint in four rows of four groups** (Spec 8.2), its sixteen
/// groups as `grouped` writes them, four to a row.
pub(super) fn fingerprint_rows(fingerprint: &str) -> Vec<String> {
    grouped(fingerprint)
        .split(' ')
        .collect::<Vec<_>>()
        .chunks(4)
        .map(|row| row.join(" "))
        .collect()
}

pub(super) fn waited(d: std::time::Duration) -> String {
    let secs = d.as_secs();
    format!("{} min {} s", secs / 60, secs % 60)
}

/// **The pane for `setup`**, read from the listener, the authority and the
/// store.
pub(super) async fn pane(
    store: &Store,
    seams: &Seams,
    setup: &Setup,
    entered: Option<Entered>,
) -> anyhow::Result<PairPane> {
    let rows = rows_of(&store.live_rows_named(&setup.name).await?);
    let now = Utc::now();
    let closed_until = setup
        .code_closed_until
        .filter(|_| setup.code_closed(now))
        .map(|t| t.format("%Y-%m-%d %H:%M:%S UTC").to_string());
    let Some(enrollment) = seams.enrollment.as_ref() else {
        return Ok(PairPane {
            live: false,
            status: "hold",
            fingerprint: Vec::new(),
            waiting: Vec::new(),
            in_step: setup.in_pairing_step(),
            paired: setup.paired.clone(),
            closed_until,
            rows,
            entered,
        });
    };
    let waiting: Vec<WaitingView> = enrollment
        .listener
        .waiting()
        .into_iter()
        .map(|w| WaitingView {
            claim: w.r#box,
            peer: w.peer.to_string(),
            waited: waited(w.waited),
            loopback: w.peer.is_loopback() && setup.virtual_machine,
        })
        .collect();
    let status = if waiting.iter().any(|w| w.loopback) {
        "fail"
    } else {
        "ok"
    };
    Ok(PairPane {
        live: cfg!(feature = "enrollment"),
        status,
        fingerprint: fingerprint_rows(&enrollment.authority.fingerprint()),
        waiting,
        in_step: setup.in_pairing_step(),
        paired: setup.paired.clone(),
        closed_until,
        rows,
        entered,
    })
}

#[cfg(feature = "enrollment")]
pub(super) use entry::{FinalizeAsk, finalize, finalize_route, route};

#[cfg(feature = "enrollment")]
mod entry {
    use std::sync::Arc;

    use axum::extract::rejection::FormRejection;
    use axum::extract::{Form, Path, State};
    use axum::http::{HeaderMap, StatusCode, header};
    use axum::response::{Html, IntoResponse, Response};
    use serde::Deserialize;

    use super::{Entered, pane, taken, taken_said};
    use crate::config::ServerConfig;
    use crate::link::exchange::{self, Ended, Exchange, Outcome};
    use crate::link::frames::{PairToBox, pair_reason};
    use crate::link::pair_code::Code;
    use crate::link::pairing::close_with;
    use crate::link::register::{AdminWrite, PairingAct, PairingRefusal};
    use crate::store::Store;
    use crate::store::admin::Refusal;
    use crate::store::audit::{PersonMethod, Principal, Target};
    use crate::store::identity::is_setup_id;
    use crate::store::key::AgentId;
    use crate::store::setup::Field;
    use crate::surfaces::admin::{
        NOT_AN_ADMIN, admin_session, fault, first_of, refused, settled, writer,
    };
    use crate::surfaces::gate::Session;

    use super::super::refusal::{Here, on_the_page};
    use super::super::{
        Face, Kept, MALFORMED_SETUP, Seams, first_answer, pair_href, pairing_page, pairing_report,
    };
    use crate::link::pairing::{Chosen, Taken, is_handle};
    use crate::store::setup::agent_name;

    /// What an entry posts: the code as typed, the confirmation that the
    /// fingerprints were compared, and, for a setup whose name a live row
    /// holds, the row whose box the pairing replaces.
    #[derive(Deserialize)]
    pub struct PairAsk {
        #[serde(default)]
        code: String,
        #[serde(default)]
        compared: Option<String>,
        #[serde(default)]
        replace: Option<String>,
    }

    const ACTION: &str = "pair";

    /// **What the comparison found**, under the setup row's lock.
    enum Compared {
        NotInStep,
        Closed,
        Missed { closed: bool },
        Matched(Box<crate::link::pairing::Taken>),
    }

    /// The answer to an entry that is not a code.
    const MALFORMED_CODE: &str = "the code is ten characters of 0-9 and A-Z without I, L, O and U, as the box shows it: check it and type it again";

    pub(in super::super) fn route(seams: Seams) -> axum::routing::MethodRouter<Store> {
        axum::routing::post(
            move |State(store): State<Store>,
                  headers: HeaderMap,
                  Path(setup): Path<String>,
                  ask: Result<Form<PairAsk>, FormRejection>| {
                let seams = seams.clone();
                async move {
                    let answer = match ask {
                        Ok(Form(ask)) => {
                            enter(store.clone(), &seams, headers.clone(), &setup, ask).await
                        }
                        Err(rejected) => rejected.into_response(),
                    };
                    on_the_page(store, &seams, headers, &setup, Here::Pair, answer).await
                }
            },
        )
    }

    async fn record_refusal(
        store: &Store,
        session: &Session,
        setup_id: &str,
        why: &str,
    ) -> Result<(), Response> {
        let principal = Principal::Person {
            person_id: &session.person_id,
            method: PersonMethod::Session,
        };
        store
            .audit_refusal(principal, Target::Setup(setup_id), ACTION, why)
            .await
            .map(|_| ())
            .map_err(fault)
    }

    /// **A code's entry** (Spec 8.2), in the admin writes' order.
    async fn enter(
        store: Store,
        seams: &Seams,
        headers: HeaderMap,
        setup_id: &str,
        ask: PairAsk,
    ) -> Response {
        if !is_setup_id(setup_id) {
            return (StatusCode::BAD_REQUEST, MALFORMED_SETUP).into_response();
        }
        // **Read in Crockford's form, a malformed entry no miss**: no
        // record, no count.
        let Ok(code) = Code::read(&ask.code) else {
            return (StatusCode::BAD_REQUEST, MALFORMED_CODE).into_response();
        };
        // **The comparison is never skipped** (Spec 8.2): the code alone
        // does not stop a party between the box and the console.
        if ask.compared.as_deref() != Some("on") {
            return (
                StatusCode::BAD_REQUEST,
                "compare the fingerprint the box shows with Weaver Web's, row by row and group for group, and confirm it before the code",
            )
                .into_response();
        }
        let replace = match ask.replace.as_deref() {
            None | Some("") => None,
            Some(spec) => match spec.parse::<AgentId>() {
                Ok(id) => Some(id),
                Err(_) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        "an agent's identity is ag- and sixteen lowercase hex",
                    )
                        .into_response();
                }
            },
        };
        let session = match writer(
            &store,
            &seams.policy,
            &headers,
            Target::Setup(setup_id),
            ACTION,
        )
        .await
        {
            Ok(session) => session,
            Err(answer) => return answer,
        };
        // **A console that serves no pairing says so past the admin gate**,
        // as every system refusal does once the person's grant stands, so
        // the gate is the first thing a person without it meets.
        let Some(enrollment) = seams.enrollment.clone() else {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                "this build of Weaver Web serves no pairing",
            )
                .into_response();
        };
        let setup = match store.setup(setup_id).await {
            Ok(Some(setup)) => setup,
            Ok(None) => return refused(&Refusal::NoSuchSetup),
            Err(e) => return fault(e),
        };
        if let Some(id) = &replace {
            match store.agent(id).await {
                Ok(Some(row))
                    if row.name == setup.name
                        && (row.gate.state == crate::link::register::CredentialState::Live
                            || row.admin.state == crate::link::register::CredentialState::Live) => {
                }
                Ok(_) => return refused(&Refusal::NoSuchAgent),
                Err(e) => return fault(e),
            }
        }
        // **One task from the field's lock through the outcome's record**
        // (Spec 8.2), which a dropped request cannot cut: the request awaits
        // what the task ended with and renders it.
        let continued = tokio::spawn(continue_entry(Entry {
            store: store.clone(),
            cfg: seams.cfg.clone(),
            enrollment,
            session: session.clone(),
            setup_id: setup_id.to_owned(),
            name: setup.name.clone(),
            code,
            replace,
        }));
        match continued.await {
            Ok(Ok(ended)) => answer(&store, seams, &session, setup_id, &setup.name, ended).await,
            Ok(Err(early)) => early,
            Err(e) => fault(anyhow::Error::new(e)),
        }
    }

    /// **What an entry's task owns**, so it runs apart from the request.
    struct Entry {
        store: Store,
        cfg: Arc<ServerConfig>,
        enrollment: super::Enrollment,
        session: Session,
        setup_id: String,
        name: String,
        code: Code,
        replace: Option<AgentId>,
    }

    /// **An entry from the field's lock through the outcome's record**
    /// (Spec 8.2), run in a task a dropped request cannot cut: what the
    /// exchange ended with, or the answer that ended the entry sooner. A
    /// match goes on in the same task to its first record, the exchange and
    /// its outcome, so a box whose code matched is answered and the act
    /// recorded with the request gone.
    async fn continue_entry(entry: Entry) -> Result<Ended, Response> {
        let Entry {
            store,
            cfg,
            enrollment,
            session,
            setup_id,
            name,
            code,
            replace,
        } = entry;
        let compared = compare(&store, &enrollment, &session, &setup_id, &code)
            .await
            .map_err(fault)?;
        let taken = match compared {
            Compared::Matched(taken) => *taken,
            Compared::NotInStep => {
                record_refusal(&store, &session, &setup_id, "setup_closed").await?;
                return Err((
                    StatusCode::CONFLICT,
                    PairingRefusal::SetupClosed.to_string(),
                )
                    .into_response());
            }
            Compared::Closed => {
                record_refusal(&store, &session, &setup_id, "the code field is closed").await?;
                return Err((
                    StatusCode::CONFLICT,
                    "five misses closed the code field for ten minutes from the fifth",
                )
                    .into_response());
            }
            Compared::Missed { closed } => {
                let words = if closed {
                    "the code matches no waiting box, and five misses close the code field for ten minutes"
                } else {
                    "the code matches no waiting box: check it against the box and enter it again"
                };
                return Err((StatusCode::CONFLICT, words).into_response());
            }
        };
        exchange_matched(Matched {
            store,
            cfg,
            enrollment,
            session,
            setup_id,
            name,
            replace,
            begun: false,
            taken,
        })
        .await
    }

    /// **What a matched entry carries on with**: the setup, the agent's
    /// name, the replaced row where one is, whether the exchange makes the
    /// setup (New agent's), and the taken connection.
    struct Matched {
        store: Store,
        cfg: Arc<ServerConfig>,
        enrollment: super::Enrollment,
        session: Session,
        setup_id: String,
        name: String,
        replace: Option<AgentId>,
        begun: bool,
        taken: Taken,
    }

    /// **A match from its first record through the outcome's record**
    /// (Spec 8.2), in the entry's task: the act's identity, the first
    /// record, the exchange under the authority lock in a task of its own,
    /// and the outcome.
    async fn exchange_matched(matched: Matched) -> Result<Ended, Response> {
        let Matched {
            store,
            cfg,
            enrollment,
            session,
            setup_id,
            name,
            replace,
            begun,
            taken,
        } = matched;
        let act = match replace {
            Some(id) => PairingAct::Replace(id),
            None => PairingAct::Pair(
                store
                    .mint_key("ag")
                    .await
                    .and_then(|id| id.parse().map_err(anyhow::Error::msg))
                    .map_err(fault)?,
            ),
        };
        let first = first_of(
            &store,
            &session,
            Target::Agent(act.agent_id().as_str()),
            act.action(),
        )
        .await?;
        // **The exchange in a task of its own**, so a panic in it still
        // reaches the outcome's record below, as an unknown.
        let task = {
            let store = store.clone();
            let setup_id = setup_id.clone();
            let person = session.person_id.clone();
            let session_id = session.session_id;
            let first = first.clone();
            let mut taken = taken;
            tokio::spawn(async move {
                // **The authority lock, waited for within the box's life**
                // (Spec 8.2), the box hearing heartbeats meanwhile: a box
                // gone ends the wait with nothing written, and a lock held
                // past the box's life by another write refuses it `busy`.
                let lock = tokio::select! {
                    lock = store.authority_lock_by(taken.ends) => lock?,
                    _ = taken.connection.lost() => return Ok(Ended::from(Outcome::BoxGone)),
                };
                let Some(mut lock) = lock else {
                    let write_bound = taken.connection.write_bound();
                    if let Some(mut connection) = taken.connection.resume().await {
                        let busy = PairToBox::Refused {
                            reason: pair_reason::BUSY.to_owned(),
                        };
                        close_with(&mut connection, &busy, write_bound).await;
                    }
                    return Ok(Ended::from(Outcome::Busy));
                };
                // The server signs under the authority it loaded, so a
                // rotation on disk since the start is refused, as every
                // register write through the server refuses it.
                crate::link::verbs::name_agrees(&cfg, &enrollment.authority)
                    .and_then(|_| {
                        crate::link::verbs::authority_still_stands(&cfg, &enrollment.authority)
                    })
                    .map_err(|e| e.context("restart the server after a rotation"))?;
                Ok::<Ended, anyhow::Error>(
                    exchange::run(
                        &mut lock,
                        Exchange {
                            authority: &enrollment.authority,
                            setup_id: &setup_id,
                            name: &name,
                            act: &act,
                            admin: AdminWrite {
                                session_id,
                                person: &person,
                                first: &first,
                                store: &store,
                            },
                            begun_by: begun.then_some(person.as_str()),
                        },
                        taken,
                    )
                    .await,
                )
            })
        };
        let ended = match task.await {
            Ok(Ok(ended)) => ended,
            Ok(Err(e)) => Ended::from(Outcome::Unknown(e)),
            Err(e) => Ended::from(Outcome::Unknown(e.into())),
        };
        let written: anyhow::Result<Result<(), Refusal>> = match ended.outcome {
            Outcome::Paired { .. } => Ok(Ok(())),
            Outcome::Unknown(ref e) if e.is::<crate::store::commit::OutcomeUnknown>() => {
                Err(anyhow::Error::new(crate::store::commit::OutcomeUnknown))
            }
            _ => Ok(Err(Refusal::Stale)),
        };
        settled(&store, &first, &written).await;
        // **The exchange's diagnostics are written here**, in the task, so a
        // request gone since the match loses none of them: an unknown's
        // error, and beside any end but `paired` the fingerprint the box
        // was answered with.
        if let Outcome::Unknown(e) = &ended.outcome {
            tracing::error!("the pairing of {setup_id} ended unknown: {e:#}");
        }
        if let (false, Some(admin)) = (
            matches!(ended.outcome, Outcome::Paired { .. }),
            &ended.answered,
        ) {
            tracing::warn!(
                "the pairing of {setup_id} ended with no row confirmed: the box was answered admin {admin}"
            );
        }
        Ok(ended)
    }

    /// **The comparison** (Spec 8.2). One exclusion per setup spans the
    /// field's check, the comparison and the miss: the setup row's lock, so
    /// entries for one setup compare one at a time against the field as the
    /// last left it, none compares once five misses have closed it, and a
    /// miss is counted and recorded whatever the request does.
    async fn compare(
        store: &Store,
        enrollment: &super::Enrollment,
        session: &Session,
        setup_id: &str,
        code: &Code,
    ) -> anyhow::Result<Compared> {
        let (field, state) = store.code_field(setup_id).await?;
        Ok(match state {
            Field::NotInStep => {
                field.release().await?;
                Compared::NotInStep
            }
            Field::Closed => {
                field.release().await?;
                Compared::Closed
            }
            Field::Open => match enrollment.listener.take_pairing(code).await {
                Some(taken) => {
                    field.release().await?;
                    Compared::Matched(Box::new(taken))
                }
                // **A miss**: counted on the setup row under the lock, then
                // one refusal record naming the setup and never the code.
                None => {
                    let closed = field.missed().await?;
                    let principal = Principal::Person {
                        person_id: &session.person_id,
                        method: PersonMethod::Session,
                    };
                    store
                        .audit_refusal(
                            principal,
                            Target::Setup(setup_id),
                            ACTION,
                            "the code matches no waiting box",
                        )
                        .await?;
                    Compared::Missed { closed }
                }
            },
        })
    }

    /// **The entry's answer**: back to the Pair page where the row stands,
    /// its way on the declaration, else the Pair page with what happened
    /// above it and, below, the rows the register holds for the name, which
    /// is what the write made.
    async fn answer(
        store: &Store,
        seams: &Seams,
        session: &Session,
        setup_id: &str,
        name: &str,
        ended: Ended,
    ) -> Response {
        let (status, entered_status, words) = match &ended.outcome {
            Outcome::Paired { .. } => {
                return (StatusCode::SEE_OTHER, [(header::LOCATION, pair_href(setup_id))])
                    .into_response();
            }
            Outcome::Refused(refusal) => (
                StatusCode::CONFLICT,
                "fail",
                format!("refused, the box told {}: {refusal}", refusal.reason()),
            ),
            Outcome::Request(why) => (
                StatusCode::CONFLICT,
                "fail",
                format!("refused, the box told request_refused: {why}"),
            ),
            Outcome::BoxGone => (
                StatusCode::CONFLICT,
                "fail",
                "the box's connection ended before its answer, so nothing was written: pair the box again".to_owned(),
            ),
            Outcome::Busy => (
                StatusCode::SERVICE_UNAVAILABLE,
                "fail",
                "another register write held Weaver Web past the box's ten minutes, so the box was refused busy and nothing was written: pair the box again".to_owned(),
            ),
            Outcome::LostWord => (
                StatusCode::CONFLICT,
                "fail",
                format!(
                    "the box did not say it wrote the answer within {} s, so nothing was written: pair the box again",
                    crate::link::listener::HANDSHAKE_SECS
                ),
            ),
            Outcome::AuthorityGone => (
                StatusCode::FORBIDDEN,
                "fail",
                "the session or the admin grant that entered the code ended before the write, so nothing was written: pair the box again".to_owned(),
            ),
            Outcome::Unknown(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "fail",
                format!(
                    "unknown: whether the pairing's write landed cannot be said. The rows below are what the register holds for {name}: compare their admin fingerprint with the one the box's unknown line shows, and adopt only where it matches"
                ),
            ),
        };
        let setup = match store.setup(setup_id).await {
            Ok(Some(setup)) => setup,
            Ok(None) => return refused(&Refusal::NoSuchSetup),
            Err(e) => return fault(e),
        };
        let chrome =
            match crate::surfaces::Chrome::for_setup(store, &session.person_id, &setup).await {
                Ok(chrome) => chrome,
                Err(e) => return fault(e),
            };
        let entered = Entered {
            status: entered_status,
            words,
            retire: matches!(
                ended.outcome,
                Outcome::Refused(PairingRefusal::BoxAndNameLive)
            ),
        };
        let pair = match pane(store, seams, &setup, Some(entered)).await {
            Ok(pair) => pair,
            Err(e) => return fault(e),
        };
        let report = match pairing_report(store, seams, &setup).await {
            Ok(report) => report,
            Err(e) => return fault(e),
        };
        let page = pairing_page(seams, session.name.clone(), chrome, &setup, pair, report);
        match askama::Template::render(&page) {
            Ok(html) => (status, Html(html)).into_response(),
            Err(e) => fault(e),
        }
    }

    /// What New agent's form posts: the agent's name, the appliance chosen
    /// by its handle, the code as typed and the confirmation that the
    /// fingerprints were compared.
    #[derive(Deserialize)]
    pub struct FinalizeAsk {
        #[serde(default)]
        name: String,
        #[serde(default)]
        appliance: String,
        #[serde(default)]
        code: String,
        #[serde(default)]
        compared: Option<String>,
    }

    /// The answer to an appliance's handle of the wrong shape.
    const NO_APPLIANCE: &str =
        "choose the appliance from the appliances awaiting final initialization";

    /// The answer to New agent's entry that is not a code.
    const MALFORMED_APPLIANCE_CODE: &str = "the code is ten characters of 0-9 and A-Z without I, L, O and U, as the appliance's console shows it: check it and type it again";

    /// What a press comes to where the name is taken, which is said beside
    /// the name.
    const NAME_TAKEN: &str = "The name is taken, so nothing was sent to the appliance. The code on its console still counts.";

    /// The answer to New agent's entry whose fingerprints were not compared.
    const NOT_COMPARED: &str =
        "Compare Weaver Web's fingerprint with the one the appliance shows, and tick the box.";

    /// The appliance chosen is no longer listed, and no wait of it ended.
    const GONE: &str = "The appliance you chose is no longer waiting. Refresh the list.";

    /// The appliance chosen waited its ten minutes.
    const WAIT_ENDED: &str = "The appliance's wait ended. Run the setup script again to dial anew.";

    /// The chosen appliance took no probe or gave no answer in time: it is
    /// still listed, so it is never called gone, and whether the code was
    /// compared is not known (the fix round of 2026-11-25).
    const SILENT: &str = "The appliance you chose did not answer in time. Enter the code again.";

    /// The chosen connection's last try missed (the brief of 2026-11-25
    /// words the count, `pairing::TRIES`).
    const CLOSED: &str = "That code missed three times, so the appliance's connection is closed. Run the setup script again to dial anew.";

    pub(in super::super) fn finalize_route(seams: Seams) -> axum::routing::MethodRouter<Store> {
        axum::routing::post(
            move |State(store): State<Store>,
                  headers: HeaderMap,
                  ask: Result<Form<FinalizeAsk>, FormRejection>| {
                let seams = seams.clone();
                async move {
                    let answer = match ask {
                        Ok(Form(ask)) => {
                            finalize(store.clone(), &seams, headers.clone(), ask, Face::NewAgent)
                                .await
                        }
                        Err(rejected) => rejected.into_response(),
                    };
                    on_the_page(store, &seams, headers, "", Here::NewAgent, answer).await
                }
            },
        )
    }

    /// **What a post kept, drawn back into New agent beside what happened**,
    /// and **every refused Finalize logged** (the Planner's brief of
    /// 2026-11-28, part 2): one line at warn naming the refusal, the admin
    /// who posted, the agent's name as typed and the words the page draws,
    /// the line's own time saying when, so a refusal can be read afterwards
    /// whatever the page showed. Never the code. Every refusal New agent
    /// draws passes here, and nothing else does.
    fn kept(session: &Session, refusal: &str, name: &str, appliance: &str, words: String) -> Kept {
        tracing::warn!(
            refusal,
            by = %session.person_id,
            name = ?name,
            words = ?words,
            "New agent's Finalize was refused"
        );
        Kept {
            name: name.to_owned(),
            appliance: appliance.to_owned(),
            entered: Some(Entered {
                status: "fail",
                words,
                retire: false,
            }),
            rows: None,
            beside: String::new(),
        }
    }

    /// **New agent's entry** (Spec 8.2), in the admin writes' order: the
    /// agent named and the chosen appliance's code entered in one post,
    /// the setup made by the exchange's write once the code matches.
    pub(in super::super) async fn finalize(
        store: Store,
        seams: &Seams,
        headers: HeaderMap,
        ask: FinalizeAsk,
        face: Face,
    ) -> Response {
        let name = match agent_name(ask.name.trim()) {
            Ok(name) => name.to_owned(),
            Err(why) => {
                let words = why.to_string();
                return malformed(&store, seams, &headers, &ask, "malformed name", words, face)
                    .await;
            }
        };
        if !is_handle(&ask.appliance) {
            let words = NO_APPLIANCE.to_owned();
            return malformed(&store, seams, &headers, &ask, "no appliance", words, face).await;
        }
        let Ok(code) = Code::read(&ask.code) else {
            let words = MALFORMED_APPLIANCE_CODE.to_owned();
            return malformed(&store, seams, &headers, &ask, "malformed code", words, face).await;
        };
        // **The comparison is never skipped** (Spec 8.2).
        if ask.compared.as_deref() != Some("on") {
            let words = NOT_COMPARED.to_owned();
            return malformed(&store, seams, &headers, &ask, "not compared", words, face).await;
        }
        let setup_id = match store.mint_key("st").await {
            Ok(setup_id) => setup_id,
            Err(e) => return fault(e),
        };
        let session = match writer(
            &store,
            &seams.policy,
            &headers,
            Target::Setup(&setup_id),
            ACTION,
        )
        .await
        {
            Ok(session) => session,
            Err(answer) => return answer,
        };
        let Some(enrollment) = seams.enrollment.clone() else {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                "this build of Weaver Web serves no pairing",
            )
                .into_response();
        };
        // **The name free of an open setup**, one refusal record where it
        // is not; the exchange's write decides a race past this read.
        match store.open_setup_named(&name).await {
            Ok(None) => {}
            Ok(Some(paired)) => {
                if let Err(answer) =
                    record_refusal(&store, &session, &setup_id, "the name is held").await
                {
                    return answer;
                }
                // **A holder never paired is pointed to its own Pair page**,
                // which New agent lists below the form.
                let (refusal, words) = if paired {
                    ("name held", Refusal::SetupNameHeld(name.clone()))
                } else {
                    (
                        "name held, unpaired",
                        Refusal::SetupNameHeldUnpaired(name.clone()),
                    )
                };
                let kept = kept(&session, refusal, &name, "", words.to_string());
                return first_answer(&store, seams, &session, StatusCode::CONFLICT, kept, face)
                    .await;
            }
            Err(e) => return fault(e),
        }
        // **The appliance resolved among the waiting**: one gone is unknown,
        // answered with no record, and one whose wait ended is said so.
        let waiting = enrollment.listener.waiting();
        let Some(claim) = waiting.into_iter().find(|w| w.handle == ask.appliance) else {
            let (status, words) = unlisted(&enrollment.listener, &ask.appliance);
            let kept = kept(&session, gone(words), &name, "", words.to_owned());
            return first_answer(&store, seams, &session, status, kept, face).await;
        };
        let claim = claim.r#box;
        // **No live agent of that name on that machine**, one refusal record
        // where one stands, before the code is compared: the appliance waits
        // on and its code is not spent. The exchange's write decides a race
        // past this read.
        match taken(&store, &name, &claim).await {
            Ok(None) => {}
            Ok(Some(said)) => {
                if let Err(answer) = record_refusal(
                    &store,
                    &session,
                    &setup_id,
                    "a live agent of that name stands on that machine",
                )
                .await
                {
                    return answer;
                }
                let words = NAME_TAKEN.to_owned();
                let mut kept = kept(&session, "name taken", &name, &ask.appliance, words);
                kept.beside = said;
                return first_answer(&store, seams, &session, StatusCode::CONFLICT, kept, face)
                    .await;
            }
            Err(e) => return fault(e),
        }
        let listener = enrollment.listener.clone();
        let continued = tokio::spawn(continue_finalize(Finalize {
            store: store.clone(),
            cfg: seams.cfg.clone(),
            enrollment,
            session: session.clone(),
            setup_id: setup_id.clone(),
            name: name.clone(),
            appliance: ask.appliance.clone(),
            code,
        }));
        // **On unknown the page draws what the write made** (Spec 8.2): the
        // register's live rows holding the name, each with its admin
        // fingerprint, which the operator compares with the appliance's
        // unknown line.
        let mut unknown = false;
        let (refusal, status, words, appliance) = match continued.await {
            Ok(Ok(Finalized::Ended(ended))) => match first_words(&ended.outcome, &name) {
                None => {
                    return (
                        StatusCode::SEE_OTHER,
                        [(header::LOCATION, pair_href(&setup_id))],
                    )
                        .into_response();
                }
                Some((status, words)) => {
                    unknown = matches!(ended.outcome, Outcome::Unknown(_));
                    let words = if matches!(
                        ended.outcome,
                        Outcome::Refused(PairingRefusal::BoxAndNameLive)
                    ) {
                        format!(
                            "{} The code is spent: run the setup script again to dial anew.",
                            taken_said(&name, &claim)
                        )
                    } else {
                        words
                    };
                    (outcome_refusal(&ended.outcome), status, words, "")
                }
            },
            Ok(Ok(Finalized::Missed { left })) => (
                "code missed".to_owned(),
                StatusCode::CONFLICT,
                format!(
                    "That code does not match the appliance you chose. {left} {} left on it.",
                    if left == 1 { "try is" } else { "tries are" }
                ),
                ask.appliance.as_str(),
            ),
            Ok(Ok(Finalized::Closed)) => (
                "connection closed".to_owned(),
                StatusCode::CONFLICT,
                CLOSED.to_owned(),
                "",
            ),
            Ok(Ok(Finalized::Silent)) => (
                "appliance silent".to_owned(),
                StatusCode::SERVICE_UNAVAILABLE,
                SILENT.to_owned(),
                ask.appliance.as_str(),
            ),
            Ok(Ok(Finalized::Gone)) => {
                let (status, words) = unlisted(&listener, &ask.appliance);
                (gone(words).to_owned(), status, words.to_owned(), "")
            }
            Ok(Err(early)) => return early,
            Err(e) => return fault(anyhow::Error::new(e)),
        };
        let mut kept = kept(&session, &refusal, &name, appliance, words);
        if unknown {
            kept.rows = match store.live_rows_named(&name).await {
                Ok(rows) => Some(super::rows_of(&rows)),
                Err(e) => return fault(e),
            };
        }
        first_answer(&store, seams, &session, status, kept, face).await
    }

    /// **A malformed entry is drawn back into New agent** (Spec 8.2; the
    /// review of pull request 214, finding 7): at 400, with its words, the
    /// name as typed and the appliance chosen kept and the code's field
    /// empty, as every later refusal is drawn. It stays no miss: the
    /// admin's session is read as New agent's own page reads it, and no
    /// record is written, no setup key minted and no connection asked.
    /// Whoever is not an admin is answered as that page answers.
    async fn malformed(
        store: &Store,
        seams: &Seams,
        headers: &HeaderMap,
        ask: &FinalizeAsk,
        refusal: &str,
        words: String,
        face: Face,
    ) -> Response {
        let session = match admin_session(store, &seams.policy, headers).await {
            Ok(Ok(session)) => session,
            Ok(Err(_)) => return (StatusCode::FORBIDDEN, NOT_AN_ADMIN).into_response(),
            Err(answer) => return answer,
        };
        let name: String = ask
            .name
            .trim()
            .chars()
            .take(crate::store::setup::NAME_MOST)
            .collect();
        let appliance = if is_handle(&ask.appliance) {
            ask.appliance.as_str()
        } else {
            ""
        };
        let kept = kept(&session, refusal, &name, appliance, words);
        first_answer(store, seams, &session, StatusCode::BAD_REQUEST, kept, face).await
    }

    /// The refusal an appliance no longer listed is logged as, by what
    /// [`unlisted`] said of it.
    fn gone(words: &str) -> &'static str {
        if words == WAIT_ENDED {
            "wait ended"
        } else {
            "appliance gone"
        }
    }

    /// The refusal an exchange's end is logged as.
    fn outcome_refusal(outcome: &Outcome) -> String {
        match outcome {
            Outcome::Paired { .. } => "paired",
            Outcome::Refused(refusal) => return format!("appliance told {}", refusal.reason()),
            Outcome::Request(_) => "appliance told request_refused",
            Outcome::BoxGone => "appliance gone before its answer",
            Outcome::Busy => "busy",
            Outcome::LostWord => "no last word",
            Outcome::AuthorityGone => "authority gone",
            Outcome::Unknown(_) => "unknown",
        }
        .to_owned()
    }

    /// **What New agent says of an appliance no longer listed**: its wait
    /// ended, else gone.
    fn unlisted(
        listener: &crate::link::listener::Listener,
        handle: &str,
    ) -> (StatusCode, &'static str) {
        if listener.wait_ended(handle) {
            (StatusCode::CONFLICT, WAIT_ENDED)
        } else {
            (StatusCode::NOT_FOUND, GONE)
        }
    }

    /// **What New agent's entry's task owns**, so it runs apart from the
    /// request.
    struct Finalize {
        store: Store,
        cfg: Arc<ServerConfig>,
        enrollment: super::Enrollment,
        session: Session,
        setup_id: String,
        name: String,
        appliance: String,
        code: Code,
    }

    /// How New agent's entry ended.
    enum Finalized {
        Ended(Ended),
        Missed { left: u8 },
        Closed,
        Silent,
        Gone,
    }

    /// **New agent's entry from the comparison through the outcome's
    /// record** (Spec 8.2), in a task a dropped request cannot cut: the
    /// chosen connection asked alone, a miss recorded, and a match carried
    /// on to the exchange, which makes the setup.
    async fn continue_finalize(entry: Finalize) -> Result<Finalized, Response> {
        let Finalize {
            store,
            cfg,
            enrollment,
            session,
            setup_id,
            name,
            appliance,
            code,
        } = entry;
        let taken = match enrollment.listener.take_chosen(&appliance, &code).await {
            Chosen::Matched(taken) => *taken,
            Chosen::Gone => return Ok(Finalized::Gone),
            Chosen::Silent => return Ok(Finalized::Silent),
            Chosen::Missed { left } => {
                record_refusal(
                    &store,
                    &session,
                    &setup_id,
                    "the code matches not the appliance chosen",
                )
                .await?;
                return Ok(Finalized::Missed { left });
            }
            Chosen::Closed => {
                record_refusal(
                    &store,
                    &session,
                    &setup_id,
                    "the code matches not the appliance chosen, and its connection is closed",
                )
                .await?;
                return Ok(Finalized::Closed);
            }
        };
        exchange_matched(Matched {
            store,
            cfg,
            enrollment,
            session,
            setup_id,
            name,
            replace: None,
            begun: true,
            taken,
        })
        .await
        .map(Finalized::Ended)
    }

    /// **What New agent says of an exchange's end**, in the appliance's
    /// words: none where it paired, which leads to the agent's Pair page.
    fn first_words(outcome: &Outcome, name: &str) -> Option<(StatusCode, String)> {
        Some(match outcome {
            Outcome::Paired { .. } => return None,
            Outcome::Refused(refusal) => (
                StatusCode::CONFLICT,
                format!("refused, the appliance was told {}: {refusal}", refusal.reason()),
            ),
            Outcome::Request(why) => (
                StatusCode::CONFLICT,
                format!("refused, the appliance was told request_refused: {why}"),
            ),
            Outcome::BoxGone => (
                StatusCode::CONFLICT,
                "the appliance's connection ended before its answer, so nothing was written: run the setup script again to dial anew".to_owned(),
            ),
            Outcome::Busy => (
                StatusCode::SERVICE_UNAVAILABLE,
                "another register write held Weaver Web past the appliance's ten minutes, so the appliance was refused busy and nothing was written: run the setup script again to dial anew".to_owned(),
            ),
            Outcome::LostWord => (
                StatusCode::CONFLICT,
                format!(
                    "the appliance did not say it wrote the answer within {} s, so nothing was written: run the setup script again to dial anew",
                    crate::link::listener::HANDSHAKE_SECS
                ),
            ),
            Outcome::AuthorityGone => (
                StatusCode::FORBIDDEN,
                "the session or the admin grant that entered the code ended before the write, so nothing was written: run the setup script again to dial anew".to_owned(),
            ),
            Outcome::Unknown(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!(
                    "unknown: whether the pairing's write landed cannot be said. The rows below are the register's live rows holding {name} as read when this page was drawn, and a row this write makes may appear a moment later: compare their admin fingerprint with the one the appliance's unknown line shows, and adopt only where it matches"
                ),
            ),
        })
    }
}
