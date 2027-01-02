//! conforms: web-a-code-that-matches-another-waiting-appliance-and-not-the-chosen-one-is-a-miss-one-refusal-record-and-writes-no-setup
//! conforms: web-a-name-an-open-setup-holds-is-refused-at-pairing-before-any-code-is-compared
//! conforms: web-a-pairings-entry-runs-from-its-comparison-to-its-outcome-in-a-task-the-request-cannot-cancel
//! conforms: web-a-name-a-live-agent-holds-on-the-appliances-machine-is-said-beside-the-name-before-its-code-is-spent
//! conforms: web-a-malformed-entry-on-the-pair-step-is-drawn-back-into-it-with-no-record
//! conforms: web-on-an-unknown-outcome-the-pair-step-draws-the-registers-live-rows-holding-the-name
//!
//! **The Pair step's entry** (Spec 8.2, 6.6), the one way an appliance
//! pairs, and what the pages draw of it: the console's fingerprint in four
//! rows of four groups, as the appliance's setup script shows it, and the
//! register's live rows holding a name, each by its box and its live
//! credentials' fingerprints as the register keeps them. **Those rows are
//! what a pairing's write made**, whether its answer was lost or not, so a
//! page never shows the answer's fingerprints in their place.
//!
//! **The entry takes the admin writes' order** (Spec 2.13; the brief of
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

use crate::link::authority::Authority;
use crate::link::listener::Listener;
use crate::link::pair_code::grouped;
use crate::link::register::Agent;
use crate::store::Store;

/// **The enrollment's seams** (Spec 8.2): the link's listener, whose boxes
/// wait and whose waiting connections an entry is compared with, and the
/// authority the server loaded, whose fingerprint the page shows and which
/// signs at an exchange.
#[derive(Clone)]
pub struct Enrollment {
    pub listener: Listener,
    pub authority: Arc<Authority>,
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

/// What a post to the Pair step came to, drawn above its form.
pub(super) struct Entered {
    pub status: &'static str,
    pub words: String,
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

#[cfg(feature = "enrollment")]
pub(super) use entry::{FinalizeAsk, finalize};

#[cfg(feature = "enrollment")]
mod entry {
    use std::sync::Arc;

    use axum::http::{HeaderMap, StatusCode, header};
    use axum::response::{IntoResponse, Response};
    use serde::Deserialize;

    use super::{Entered, taken, taken_said};
    use crate::config::ServerConfig;
    use crate::link::exchange::{self, Ended, Exchange, Outcome};
    use crate::link::frames::{PairToBox, pair_reason};
    use crate::link::pair_code::Code;
    use crate::link::pairing::close_with;
    use crate::link::register::{AdminWrite, PAIR, PairingRefusal};
    use crate::store::Store;
    use crate::store::admin::Refusal;
    use crate::store::audit::{PersonMethod, Principal, Target};
    use crate::store::key::AgentId;
    use crate::surfaces::admin::{NOT_AN_ADMIN, admin_session, fault, first_of, settled, writer};
    use crate::surfaces::gate::Session;

    use super::super::workbench::pair_answer;
    use super::super::{Kept, Seams, pair_href};
    use crate::link::pairing::{Chosen, Taken, is_handle};
    use crate::store::setup::agent_name;

    const ACTION: &str = "pair";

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

    /// **What a matched entry carries on with**: the setup the exchange makes,
    /// the agent's name, and the taken connection.
    struct Matched {
        store: Store,
        cfg: Arc<ServerConfig>,
        enrollment: super::Enrollment,
        session: Session,
        setup_id: String,
        name: String,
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
            taken,
        } = matched;
        let agent_id: AgentId = store
            .mint_key("ag")
            .await
            .and_then(|id| id.parse().map_err(anyhow::Error::msg))
            .map_err(fault)?;
        let first = first_of(&store, &session, Target::Agent(agent_id.as_str()), PAIR).await?;
        // **The exchange in a task of its own**, so a panic in it still
        // reaches the outcome's record below, as an unknown.
        let task = {
            let store = store.clone();
            let setup_id = setup_id.clone();
            let person = session.person_id.clone();
            let (session_id, asked) = (session.session_id, session.read_at);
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
                            agent_id: &agent_id,
                            admin: AdminWrite {
                                session_id,
                                person: &person,
                                first: &first,
                                store: &store,
                                asked,
                            },
                            begun_by: &person,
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

    /// What the Pair step's form posts: the agent's name, the appliance chosen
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

    /// The answer to the Pair step's entry that is not a code.
    const MALFORMED_APPLIANCE_CODE: &str = "the code is ten characters of 0-9 and A-Z without I, L, O and U, as the appliance's console shows it: check it and type it again";

    /// What a press comes to where the name is taken, which is said beside
    /// the name.
    const NAME_TAKEN: &str = "The name is taken, so nothing was sent to the appliance. The code on its console still counts.";

    /// The answer to the Pair step's entry whose fingerprints were not compared.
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

    /// **What a post kept, drawn back into the Pair step beside what happened**,
    /// and **every refused Finalize logged** (the Planner's brief of
    /// 2026-11-28, part 2): one line at warn naming the refusal, the admin
    /// who posted, the agent's name as typed and the words the page draws,
    /// the line's own time saying when, so a refusal can be read afterwards
    /// whatever the page showed. Never the code. Every refusal the Pair step
    /// draws passes here, and nothing else does.
    fn kept(session: &Session, refusal: &str, name: &str, appliance: &str, words: String) -> Kept {
        tracing::warn!(
            refusal,
            by = %session.person_id,
            name = ?name,
            words = ?words,
            "the Pair step's Finalize was refused"
        );
        Kept {
            name: name.to_owned(),
            appliance: appliance.to_owned(),
            entered: Some(Entered {
                status: "fail",
                words,
            }),
            rows: None,
            beside: String::new(),
        }
    }

    /// **The Pair step's entry** (Spec 8.2), in the admin writes' order: the
    /// agent named and the chosen appliance's code entered in one post,
    /// the setup made by the exchange's write once the code matches.
    pub(in super::super) async fn finalize(
        store: Store,
        seams: &Seams,
        headers: HeaderMap,
        ask: FinalizeAsk,
        htmx: bool,
    ) -> Response {
        let name = match agent_name(ask.name.trim()) {
            Ok(name) => name.to_owned(),
            Err(why) => {
                let words = why.to_string();
                return malformed(&store, seams, &headers, &ask, "malformed name", words, htmx)
                    .await;
            }
        };
        if !is_handle(&ask.appliance) {
            let words = NO_APPLIANCE.to_owned();
            return malformed(&store, seams, &headers, &ask, "no appliance", words, htmx).await;
        }
        let Ok(code) = Code::read(&ask.code) else {
            let words = MALFORMED_APPLIANCE_CODE.to_owned();
            return malformed(&store, seams, &headers, &ask, "malformed code", words, htmx).await;
        };
        // **The comparison is never skipped** (Spec 8.2).
        if ask.compared.as_deref() != Some("on") {
            let words = NOT_COMPARED.to_owned();
            return malformed(&store, seams, &headers, &ask, "not compared", words, htmx).await;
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
                // **A holder never paired is said to be one**: nothing pairs
                // it any more.
                let (refusal, words) = if paired {
                    ("name held", Refusal::SetupNameHeld(name.clone()))
                } else {
                    (
                        "name held, unpaired",
                        Refusal::SetupNameHeldUnpaired(name.clone()),
                    )
                };
                let kept = kept(&session, refusal, &name, "", words.to_string());
                return pair_answer(&store, seams, &session, StatusCode::CONFLICT, kept, htmx)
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
            return pair_answer(&store, seams, &session, status, kept, htmx).await;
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
                return pair_answer(&store, seams, &session, StatusCode::CONFLICT, kept, htmx)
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
        pair_answer(&store, seams, &session, status, kept, htmx).await
    }

    /// **A malformed entry is drawn back into the Pair step** (Spec 8.2; the
    /// review of pull request 214, finding 7): at 400, with its words, the
    /// name as typed and the appliance chosen kept and the code's field
    /// empty, as every later refusal is drawn. It stays no miss: the
    /// admin's session is read as the Pair step's own page reads it, and no
    /// record is written, no setup key minted and no connection asked.
    /// Whoever is not an admin is answered as that page answers.
    async fn malformed(
        store: &Store,
        seams: &Seams,
        headers: &HeaderMap,
        ask: &FinalizeAsk,
        refusal: &str,
        words: String,
        htmx: bool,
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
        pair_answer(store, seams, &session, StatusCode::BAD_REQUEST, kept, htmx).await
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

    /// **What the Pair step says of an appliance no longer listed**: its wait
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

    /// **What the Pair step's entry's task owns**, so it runs apart from the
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

    /// How the Pair step's entry ended.
    enum Finalized {
        Ended(Ended),
        Missed { left: u8 },
        Closed,
        Silent,
        Gone,
    }

    /// **The Pair step's entry from the comparison through the outcome's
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
            taken,
        })
        .await
        .map(Finalized::Ended)
    }

    /// **What the Pair step says of an exchange's end**, in the appliance's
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
