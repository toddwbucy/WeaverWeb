//! conforms: web-an-acknowledgement-names-the-version-it-read
//! conforms: web-unload-follows-only-a-confirmed-save-point
//!
//! **Alerts on the agent page, their acknowledgement, and the operator's
//! decisions** (Spec 2.14; act 12, PR 1; the operator's rulings of
//! 2026-10-14). Everyone holding a grant on an agent sees its alerts; a
//! person holding `operator` on it acknowledges one, naming the version
//! they read, in the admin writes' order: parse, the session, the grant
//! (no grant answered as an unknown agent, no `operator` 403, each one
//! refusal record), resolve, then one transaction under the identity
//! exclusion that re-checks both and writes the acknowledgement with its
//! audit record.
//!
//! **A decision prompt's options are chosen here**, and choosing never
//! acknowledges. "Save point, then unload" is one person's choice run as two
//! of that person's asks, each admitted, held, recorded and audited, in a
//! task the request cannot cut; the `unload` is asked only on the save
//! point's hash-confirmed answer, and any other answer ends the sequence
//! with no `unload` and an alert of its own. "Force-unload" is one ask.

use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};

use askama::Template;

use crate::link::frames::VerbOutcome;
use crate::link::listener::{
    Act, Admission, Asker, FORCE_UNLOAD, Listener, SAVE_POINT_THEN_UNLOAD, VerbError,
};
use crate::store::alerts::{Alert, AlertKind, Raise, acknowledge_in};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::{is_agent_id, session_stands};
use crate::store::{AgentId, Store};
use crate::surfaces::reading::{
    NO_SUCH_AGENT, Seams, fault, in_place, not_found, refusal_status, refuse, session_of,
};

/// An alert's identity in its shape: `al-` and sixteen hex digits.
pub fn is_alert_id(id: &str) -> bool {
    id.len() == 19
        && id.starts_with("al-")
        && id[3..]
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// An acknowledgement's form: the version the person read.
#[derive(serde::Deserialize)]
pub(super) struct AckForm {
    pub(super) version: String,
}

/// A decision's form: the option chosen.
#[derive(serde::Deserialize)]
pub(super) struct ChoiceForm {
    option: String,
    /// The run that the prompt was drawn for.
    run: Option<String>,
}

/// Why a prompt without its run's name offers no choice.
const NAMES_NO_RUN: &str = "This prompt does not say which run of the agent it is about, so no choice is offered here. Read how the agent stands, and use the verbs below.";
/// Why a prompt offers no choice while the loaded run is not known.
const RUN_NOT_KNOWN: &str = "Which run of the agent is loaded now is not known here, so no choice is offered. Read how the agent stands, and use the verbs below.";
/// Why a choice that does not carry its prompt's own run is not taken.
const ANOTHER_RUN: &str = "This choice does not name the run that its prompt is about, so nothing was asked. Load the page again.";

/// **Whether the prompt's run is over** (Spec 2.14): another run is `loaded`, or
/// none is and the agent's last word, `state`, is that it is unloaded. Such a
/// prompt is not drawn, and its alert stands until it is acknowledged.
pub(super) fn is_over(alert: &Alert, loaded: Option<&str>, state: Option<&str>) -> bool {
    match (alert.run.as_deref(), loaded) {
        (None, _) => false,
        (Some(run), Some(loaded)) => run != loaded,
        (Some(_), None) => state == Some("unloaded"),
    }
}

/// **Why a prompt that is drawn offers no choice** (Spec 2.14): it names no run,
/// or which run is `loaded` is not known. None where its own run is that one.
pub(super) fn no_choice(alert: &Alert, loaded: Option<&str>) -> Option<&'static str> {
    match alert.run.as_deref() {
        None => Some(NAMES_NO_RUN),
        run if run != loaded => Some(RUN_NOT_KNOWN),
        _ => None,
    }
}

/// **Acknowledge an alert** (Spec 2.14), in the admin writes' order.
pub(super) async fn acknowledge(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    alert: String,
    version: String,
) -> Response {
    if !is_agent_id(&agent) || !is_alert_id(&alert) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent or the alert is not of its identity's shape",
        )
            .into_response();
    }
    let Ok(version) = version.parse::<i64>() else {
        return (StatusCode::BAD_REQUEST, "the version is not a number").into_response();
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let principal = Principal::Person {
        person_id: &session.person_id,
        method: PersonMethod::Session,
    };
    // **The grant, before the alert is looked up**: no grant on the agent
    // answers as an unknown agent, a grant without `operator` is 403, each
    // one refusal record, so the page is no oracle.
    let roles = match store.roles_on(&session.person_id, &id).await {
        Ok(roles) => roles,
        Err(e) => return fault(e),
    };
    let refused = if roles.is_empty() {
        Some((StatusCode::NOT_FOUND, "no grant on the agent"))
    } else if !roles.iter().any(|r| r == "operator") {
        Some((
            StatusCode::FORBIDDEN,
            "only a person holding operator on the agent acknowledges its alerts",
        ))
    } else {
        None
    };
    if let Some((status, why)) = refused {
        return match store
            .audit_refusal(principal, Target::Alert(&alert), "acknowledge", why)
            .await
        {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => (status, why).into_response(),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        };
    }
    // **Resolved**: an alert that is not this agent's is unknown, nothing
    // recorded of it.
    match store.alert(&alert).await {
        Ok(Some(found)) if found.agent_id == id.as_str() => {}
        Ok(_) => return not_found(),
        Err(e) => return fault(e),
    }
    // **First record to outcome in a task a dropped request cannot cut** (Spec 2.13).
    crate::surfaces::admin::step_four(&seams.policy, async move {
        let principal = Principal::Person {
            person_id: &session.person_id,
            method: PersonMethod::Session,
        };
        let first = match store
            .audit_first(principal, Target::Alert(&alert), "acknowledge")
            .await
        {
            Ok(first) => first,
            Err(e) => return fault(e.context("the first record could not be written")),
        };
        let landed = acknowledged(
            &store,
            session.session_id,
            &session.person_id,
            &id,
            &alert,
            version,
            &first,
        )
        .await;
        // **A commit whose fate is unknown writes no outcome** (Spec 2.13), so
        // a later read of the audit can still settle it.
        let unknown = crate::store::commit::outcome_unknown(&landed);
        match landed {
            Ok(Landed::Done) => (
                StatusCode::SEE_OTHER,
                [(header::LOCATION, format!("/agents/{agent}"))],
            )
                .into_response(),
            Ok(Landed::AuthorityGone) => {
                let _ = store.audit_outcome(&first, false).await;
                (
                    StatusCode::FORBIDDEN,
                    "your session or your operator grant ended before the acknowledgement",
                )
                    .into_response()
            }
            Ok(Landed::Stale) => {
                let _ = store.audit_outcome(&first, false).await;
                (
                    StatusCode::CONFLICT,
                    "the alert changed or was acknowledged since you read it; read it again",
                )
                    .into_response()
            }
            Err(e) => {
                if !unknown {
                    let _ = store.audit_outcome(&first, false).await;
                }
                fault(e)
            }
        }
    })
    .await
}

enum Landed {
    Done,
    AuthorityGone,
    Stale,
}

/// **The acknowledgement's transaction**, holding the identity exclusion
/// shared: the session and the `operator` grant re-checked, then the write
/// at the version read, its `ok` outcome committed with it.
async fn acknowledged(
    store: &Store,
    session_id: i64,
    person: &str,
    agent: &AgentId,
    alert: &str,
    version: i64,
    first: &str,
) -> anyhow::Result<Landed> {
    let mut tx = crate::store::access::shared_hold(store).await?;
    let operator: bool = if session_stands(&mut tx, session_id, person).await? {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM role_grant WHERE person_id = $1 AND agent_id = $2 \
             AND role = 'operator' AND revoked_at IS NULL)",
        )
        .bind(person)
        .bind(agent.as_str())
        .fetch_one(&mut *tx)
        .await?
    } else {
        false
    };
    if !operator {
        tx.rollback().await?;
        return Ok(Landed::AuthorityGone);
    }
    if !acknowledge_in(&mut tx, alert, version, person).await? {
        tx.rollback().await?;
        return Ok(Landed::Stale);
    }
    crate::store::commit::commit_with_outcome(tx, "alert acknowledge", store, first).await?;
    Ok(Landed::Done)
}

/// **A save point confirmed by its hash** (`weaver-admin-operator-contract`
/// section 5 at `toddwbucy/WeaverAgent` `55fbc66`): exit 0, an answer of
/// kind `save_point_taken`, and a report naming its save point's digest, a
/// string of at most 256 bytes and no space or control. **Nothing else
/// confirms**, and the prompt never promises more: the read-back that makes
/// the answer is served from the page cache, so durability on the device
/// rests on admin's syncs before it.
pub fn confirmed(outcome: &VerbOutcome) -> Option<String> {
    if outcome.exit_code != Some(0) {
        return None;
    }
    let answer = outcome.answer.as_ref()?;
    if answer.get("kind")?.as_str()? != "save_point_taken" {
        return None;
    }
    let digest = answer.get("report")?.get("save_point")?.as_str()?;
    let shaped =
        !digest.is_empty() && digest.len() <= 256 && digest.chars().all(|c| c.is_ascii_graphic());
    shaped.then(|| digest.to_owned())
}

/// One step of a decision's sequence, as the page shows it.
#[derive(Debug)]
pub struct Step {
    pub verb: String,
    pub first: String,
    pub status: String,
    /// **The server's refusal of the step's ask**, kept typed so the
    /// answer takes its status (Spec 2.8): none where the step was asked.
    pub refused: Option<VerbError>,
}

/// **"Save point, then unload"** (ruling 2), run in the task the request
/// detaches: the `save-point` asked as the person's, then the `unload` only
/// on its hash-confirmed answer. Any other answer stops the sequence with no
/// `unload`; a confirmation missing from an answer that was otherwise
/// admin's raises its own alert, a refusal or a fault having raised theirs
/// at the door.
///
/// **One place for the whole sequence**: the choice's one admission is
/// handed to each ask and back ([`Listener::ask_under`]), and held across
/// the waits for each answer, so a recovery takes exactly one of the
/// person's places for its whole life. Released at an ask's enqueue, the
/// sequence would wait on the save point's answer, unbounded, holding
/// nothing, and a person could pile up such waits past their share;
/// admitted again for the unload, one recovery would take two places, and
/// a person's other asks could shed its own steps.
pub async fn save_point_then_unload(
    listener: Listener,
    admission: Admission,
    asker: Asker,
    agent: AgentId,
    run: Option<String>,
) -> Vec<Step> {
    let mut steps = Vec::new();
    let (admission, asked) = listener
        .ask_under(
            admission,
            &asker,
            &agent,
            Act::pressed("save-point", run.clone()),
        )
        .await;
    let saved = match asked {
        Ok(enqueued) => {
            let first = enqueued.first.clone();
            (first, enqueued.answer().await)
        }
        Err(refused) => {
            steps.push(Step {
                verb: "save-point".into(),
                first: String::new(),
                status: format!("not asked: {refused}"),
                refused: Some(refused),
            });
            return steps;
        }
    };
    let (first, answered) = saved;
    let digest = match &answered {
        Ok(outcome) => confirmed(outcome),
        Err(_) => None,
    };
    let Some(digest) = digest else {
        let status = match &answered {
            Ok(outcome) => format!(
                "answered without a hash-confirmed save point (exit {:?}); no unload sent",
                outcome.exit_code
            ),
            Err(e) => format!("{e}; no unload sent"),
        };
        if let Ok(outcome) = &answered
            && outcome.exit_code == Some(0)
        {
            listener.alerts().raise(crate::alerting::Failure {
                raise: Raise {
                    agent: agent.clone(),
                    kind: AlertKind::Failed,
                    subject: "save-point".into(),
                    summary: "the save point answered without a hash-confirmed report; the unload was not sent".into(),
                    detail: outcome.answer.as_ref().map(|a| a.to_string()).unwrap_or_default(),
                    first: Some(first.clone()),
                    options: Vec::new(),
                    run: None,
                    source: "server",
                    once: false,
                },
                plane: "admin",
                principal: asker.person_id.clone(),
                outcome: "failed",
                reason: serde_json::json!({ "unconfirmed": outcome.answer }),
                once_granted: false,
            });
        }
        steps.push(Step {
            verb: "save-point".into(),
            first,
            status,
            refused: None,
        });
        return steps;
    };
    steps.push(Step {
        verb: "save-point".into(),
        first,
        status: format!("taken and read back to its manifest line, {digest}"),
        refused: None,
    });
    let Some(admission) = admission else {
        steps.push(Step {
            verb: "unload".into(),
            first: String::new(),
            status: "not asked: the save point's ask ended abnormally".into(),
            refused: Some(VerbError::Server(
                "the save point's ask ended abnormally".into(),
            )),
        });
        return steps;
    };
    let (_admission, asked) = listener
        .ask_under(admission, &asker, &agent, Act::pressed("unload", run))
        .await;
    match asked {
        Ok(enqueued) => {
            let first = enqueued.first.clone();
            let status = match enqueued.answer().await {
                Ok(outcome) if outcome.exit_code == Some(0) => "admin's answer".to_owned(),
                Ok(outcome) => format!(
                    "admin's refusal: {}",
                    outcome
                        .answer
                        .as_ref()
                        .and_then(|a| a.get("kind"))
                        .and_then(|k| k.as_str())
                        .unwrap_or("unnamed")
                ),
                Err(e) => e.to_string(),
            };
            steps.push(Step {
                verb: "unload".into(),
                first,
                status,
                refused: None,
            });
        }
        Err(refused) => steps.push(Step {
            verb: "unload".into(),
            first: String::new(),
            status: format!("not asked: {refused}"),
            refused: Some(refused),
        }),
    }
    steps
}

#[derive(Template)]
#[template(path = "decision.html")]
struct DecisionPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    option: String,
    steps: Vec<Step>,
    pending: bool,
}

/// **A decision's steps drawn below the decision pane** (Spec 2.14, 2.13),
/// the fragment the decision page carries too.
#[derive(Template)]
#[template(path = "decision_steps.html")]
struct DecisionSteps {
    option: String,
    steps: Vec<Step>,
    pending: bool,
}

/// **Choose a decision prompt's option** (ruling 2): parse, the session,
/// the admission, resolve the open prompt on the agent naming the option;
/// then the choice runs as the person's own asks, each checked as any ask,
/// and the page shows each step, or that it runs on past the bound.
/// Choosing never acknowledges the prompt. **Through htmx the steps are
/// drawn below the decision pane**, a refusal among them at its own
/// status; a choice made without htmx gets the decision page, as before.
pub(super) async fn choose(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    (agent, alert): (String, String),
    ChoiceForm { option, run }: ChoiceForm,
) -> Response {
    let htmx = in_place(&headers);
    let refused = |status: StatusCode, words: &str| refuse(htmx, status, "the decision", words);
    if !is_agent_id(&agent) || !is_alert_id(&alert) {
        return refused(
            StatusCode::BAD_REQUEST,
            "the agent or the alert is not of its identity's shape",
        );
    }
    if option != SAVE_POINT_THEN_UNLOAD && option != FORCE_UNLOAD {
        return refused(StatusCode::BAD_REQUEST, "not an option");
    }
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let Some(admission) = seams.asker.admit_ask(&session.person_id) else {
        return refused(
            StatusCode::SERVICE_UNAVAILABLE,
            &VerbError::Shed.to_string(),
        );
    };
    // **No grant answers as an unknown agent before the alert is looked
    // up**, so the page is no oracle for alert identities; the grants' verbs
    // are each ask's own check, under its hold, with its refusal record.
    match store.roles_on(&session.person_id, &id).await {
        Ok(roles) if roles.is_empty() => return refused(StatusCode::NOT_FOUND, NO_SUCH_AGENT),
        Ok(_) => {}
        Err(e) => return fault(e),
    }
    // Resolved: the open prompt on this agent that offers the option.
    match store.alert(&alert).await {
        Ok(Some(found))
            if found.agent_id == id.as_str()
                && found.acknowledged_at.is_none()
                && found.options.iter().any(|o| o == &option) =>
        {
            // **A choice goes to the run of its prompt alone**, so none is
            // taken for a prompt that names no run, nor one that carries
            // another. Whether that run is the loaded one is judged as the ask
            // goes out.
            if found.run.is_none() {
                return refused(StatusCode::CONFLICT, NAMES_NO_RUN);
            }
            if found.run != run {
                return refused(StatusCode::CONFLICT, ANOTHER_RUN);
            }
        }
        Ok(_) => return refused(StatusCode::NOT_FOUND, NO_SUCH_AGENT),
        Err(e) => return fault(e),
    }
    let asker = Asker::session(session.session_id, session.person_id.clone());
    let listener = seams.asker.clone();
    let sequence = if option == SAVE_POINT_THEN_UNLOAD {
        let (listener, asker, agent) = (listener.clone(), asker.clone(), id.clone());
        tokio::spawn(
            async move { save_point_then_unload(listener, admission, asker, agent, run).await },
        )
    } else {
        let (listener, asker, agent) = (listener.clone(), asker.clone(), id.clone());
        tokio::spawn(async move {
            let mut steps = Vec::new();
            // The one place held to the answer, as the sequence holds it.
            let (_admission, asked) = listener
                .ask_under(admission, &asker, &agent, Act::pressed("force-unload", run))
                .await;
            match asked {
                Ok(enqueued) => {
                    let first = enqueued.first.clone();
                    let status = match enqueued.answer().await {
                        Ok(outcome) if outcome.exit_code == Some(0) => {
                            "admin's answer: forced; where no save point could be taken first, an alert at the next load says what came back".to_owned()
                        }
                        Ok(_) => "admin's refusal".to_owned(),
                        Err(e) => e.to_string(),
                    };
                    steps.push(Step {
                        verb: "force-unload".into(),
                        first,
                        status,
                        refused: None,
                    });
                }
                Err(refused) => steps.push(Step {
                    verb: "force-unload".into(),
                    first: String::new(),
                    status: format!("not asked: {refused}"),
                    refused: Some(refused),
                }),
            }
            steps
        })
    };
    let (status, steps, pending) = match tokio::time::timeout(seams.asker.silence(), sequence).await
    {
        // **A refusal at its own status** (Spec 2.8, 2.14), by the rule an
        // ask in place takes: a sequence stops at its first refusal, so the
        // steps carry at most one. No grant answers as an unknown agent; a
        // fault is not a state to draw, so it answers 500 and htmx leaves
        // the pane as it stood, what was taken before it being in the audit
        // and the row. admin's own refusal is an asked verb answering, 200.
        Ok(Ok(steps)) => match steps.iter().find_map(|s| s.refused.as_ref()) {
            None => (StatusCode::OK, steps, false),
            Some(refusal) => match refusal_status(refusal) {
                StatusCode::NOT_FOUND => return refused(StatusCode::NOT_FOUND, NO_SUCH_AGENT),
                StatusCode::INTERNAL_SERVER_ERROR => {
                    return fault(anyhow::anyhow!(
                        "a decision's step was not asked: {refusal}"
                    ));
                }
                status => (status, steps, false),
            },
        },
        Ok(Err(e)) => return fault(anyhow::anyhow!("the decision's task ended: {e}")),
        Err(_) => (StatusCode::ACCEPTED, Vec::new(), true),
    };
    if htmx {
        return match (DecisionSteps {
            option,
            steps,
            pending,
        })
        .render()
        {
            Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
            Err(e) => fault(e),
        };
    }
    let (admin, chrome) = match (
        store.is_admin(&session.person_id).await,
        super::Chrome::for_agent(&store, &session.person_id, &agent).await,
    ) {
        (Ok(admin), Ok(chrome)) => (admin, chrome),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    match (DecisionPage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        agent_id: agent,
        option,
        steps,
        pending,
    })
    .render()
    {
        Ok(html) => (status, Html(html)).into_response(),
        Err(e) => fault(e),
    }
}
